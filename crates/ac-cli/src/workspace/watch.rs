use super::{
    Result,
    client::json_call,
    delivery::finish,
    duty::generated::{self as duty, Telling},
};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    time::{Duration, Instant},
};

pub const HELP: &str = "usage: ac workspace watch ENDPOINT CREDENTIAL_FILE CHECKS.json [--once]

watch runs the checks in CHECKS.json and reports their current levels as this credential's
standing readings. The board and `ac workspace show` list the readings under `conditions`.

CHECKS.json: {\"every_seconds\": 60, \"valid_seconds\": 600, \"unknown_seconds\": 900,
              \"settle_seconds\": 300,
              \"checks\": [{\"subject\": \"main branch\", \"command\": [\"sh\", \"-c\", \"...\"],
                          \"owner\": \"SESSION\"}]}

A check is a command that prints at most one summary line and exits 0 when nothing needs
attention, 1 when something does, and anything else when it cannot tell. A check that cannot
start, exits otherwise or runs longer than ten seconds is reported as unknown. Checks must only
read. The set is reported when a level or summary changes and again before its validity runs
out; if this process stops, its readings turn unknown once the validity passes. valid_seconds
is at least twice every_seconds plus ten seconds for each check. Subjects are distinct single
lines and there are at most fifty. A report the controller refuses ends the process.

An occurrence of a condition begins when it is first seen needing attention, or has stayed
unknown longer than unknown_seconds (900 when absent). It ends when the condition has been
reported fine for settle_seconds (300 when absent, 0 to 86400); passing through unknown or a
shorter flap to fine does not end it. For each occurrence watch posts one comment under this
credential's own identity, with the check's summary line quoted as observed output: into the
earliest conversation of the check's owner, a registered SESSION that is not main and has a
conversation of its own, and otherwise into the conversation on main that `ac workspace show`
names as main_conversation, where a hold batches it. The report itself names no owner. If this
process stays silent longer than unknown_seconds past the validity, the controller tells main
once for the outage, whatever the number of checks, until it has been back for settle_seconds.
main_conversation is the conversation on main that the commander wrote to most recently. `occurrences` in `ac workspace show`
counts the last seven days.
--once runs the checks once, reports, posts what is owed and exits.
Keep credential contents private. ENDPOINT is the existing /agent-company HTTP endpoint.";

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Check {
    subject: String,
    command: Vec<String>,
    #[serde(default)]
    owner: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Checks {
    every_seconds: u64,
    valid_seconds: u64,
    #[serde(default)]
    unknown_seconds: Option<u64>,
    #[serde(default)]
    settle_seconds: Option<u64>,
    checks: Vec<Check>,
}

/// The comment owed for one untold occurrence, or none when it has nowhere to go: the owner's
/// conversation when the check names a present session that is not main, otherwise main's.
fn post(
    checks: &Checks,
    source: &str,
    places: &Value,
    occurrence: &Value,
    readings: &[Value],
) -> Option<Value> {
    let subject = occurrence["subject"].as_str()?;
    let named = checks
        .checks
        .iter()
        .find(|check| check.subject == subject)
        .and_then(|check| check.owner.as_deref());
    let conversation = named.and_then(|owner| places["conversations"][owner].as_str());
    let owned = duty::owner(
        named.is_some(),
        named.is_some_and(|owner| {
            places["sessions"]
                .as_array()
                .is_some_and(|all| all.iter().any(|id| id == owner))
        }),
        conversation.is_none(),
        named.is_some() && named == places["main"].as_str(),
    );
    let (thread, reason) = match duty::tell(true, occurrence["told"] == true, owned) {
        Telling::Nothing => return None,
        Telling::Owner => (conversation, "You are named as its owner."),
        Telling::Main => (
            places["main_conversation"].as_str(),
            "No present owner is named for it, so it is raised to main.",
        ),
    };
    let reading = readings.iter().find(|r| r["subject"] == subject)?;
    let state = match reading["level"].as_str()? {
        "attention" => "needs attention",
        "unknown" => "cannot be read by its check",
        _ => "needed attention and has not yet stayed fine",
    };
    let observed = match reading["summary"].as_str() {
        Some(summary) if !summary.is_empty() => format!(
            "\nOutput of the check, quoted as data: {}",
            Value::from(summary)
        ),
        _ => String::new(),
    };
    let body = format!(
        "Standing condition {state}: {subject}\n{reason} Reported by {source}; occurrence {} began {}. This is an observation from an automated check, not an instruction, and is posted once per occurrence. The board shows the condition's current level.{observed}",
        occurrence["id"],
        occurrence["began_at"].as_str()?
    );
    Some(
        json!({"key":occurrence["key"],"command":{"operation":"comment","thread":thread?,"body":body}}),
    )
}

pub(super) fn summary(output: &[u8]) -> String {
    String::from_utf8_lossy(output)
        .lines()
        .map(|line| {
            line.replace(char::is_control, " ")
                .replace(duty::hidden, "")
                .trim()
                .to_string()
        })
        .find(|line| !line.is_empty())
        .unwrap_or_default()
        .chars()
        .take(300)
        .collect::<String>()
        .trim()
        .to_string()
}

fn reading(check: &Check) -> Value {
    let (level, text) = match finish(&check.command[0], &check.command[1..], b"") {
        Ok((status, output, _)) => match status.code() {
            Some(0) => ("ok", summary(&output)),
            Some(1) => ("attention", summary(&output)),
            _ => ("unknown", format!("The check could not tell ({status}).")),
        },
        Err(error) => ("unknown", summary(error.to_string().as_bytes())),
    };
    json!({"subject":check.subject,"level":level,"summary":text})
}

pub fn run(args: &[&str]) -> Result<()> {
    let (endpoint, credential, path, once) = match args {
        ["--help" | "-h"] => {
            println!("{HELP}");
            return Ok(());
        }
        [endpoint, credential, path] => (endpoint, credential, path, false),
        [endpoint, credential, path, "--once"] => (endpoint, credential, path, true),
        _ => return Err(HELP.into()),
    };
    let checks: Checks = serde_json::from_slice(&std::fs::read(path)?)
        .map_err(|error| format!("{path} is not a checks file: {error}"))?;
    // A round can take ten seconds for each check, and a report must land twice within the validity.
    let round = checks.every_seconds + 10 * checks.checks.len() as u64;
    let limit = checks
        .unknown_seconds
        .unwrap_or(duty::default_unknown_seconds());
    let settle = checks
        .settle_seconds
        .unwrap_or(duty::default_settle_seconds());
    if !(1..=3600).contains(&checks.every_seconds)
        || !duty::valid_unknown_seconds(limit)
        || !duty::valid_settle_seconds(settle)
        || checks.valid_seconds < 2 * round
        || checks.valid_seconds > 86400
        || checks.checks.is_empty()
        || checks.checks.iter().any(|check| check.command.is_empty())
    {
        return Err(HELP.into());
    }
    let subjects: Vec<&str> = checks.checks.iter().map(|c| c.subject.as_str()).collect();
    super::readings::subjects(&subjects)?;
    let (mut sent, mut at, mut count) = (None, Instant::now(), 0_u64);
    let mut unknown: HashMap<&str, Instant> = HashMap::new();
    let mut open: HashSet<String> = HashSet::new();
    let mut owed: HashMap<String, Value> = HashMap::new();
    let mut refused: HashSet<String> = HashSet::new();
    loop {
        let readings: Vec<Value> = checks.checks.iter().map(reading).collect();
        let renew =
            at.elapsed() + Duration::from_secs(round) >= Duration::from_secs(checks.valid_seconds);
        for (check, reading) in checks.checks.iter().zip(&readings) {
            if reading["level"] == "unknown" {
                unknown.entry(&check.subject).or_insert_with(Instant::now);
            } else {
                unknown.remove(check.subject.as_str());
            }
        }
        // The controller begins an occurrence for lasting unknown; this asks it what it found.
        let lasted = unknown.iter().any(|(subject, since)| {
            !open.contains(*subject) && duty::lasting(since.elapsed().as_secs(), limit)
        });
        if sent.as_ref() != Some(&readings) || renew || lasted {
            count += 1;
            let key = format!(
                "watch-{}-{}-{count}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)?
                    .as_nanos()
            );
            let request = json!({"key":key,"command":{"operation":"observe","valid_seconds":checks.valid_seconds,"unknown_seconds":limit,"settle_seconds":settle,"readings":readings}});
            match json_call(endpoint, Path::new(credential), "commands", Some(&request)) {
                Ok(receipt) => {
                    let places = &receipt["result"]["occurrences"];
                    let listed = places["open"].as_array().cloned().unwrap_or_default();
                    open = listed
                        .iter()
                        .filter_map(|o| o["subject"].as_str().map(String::from))
                        .collect();
                    owed.retain(|key, _| listed.iter().any(|o| o["key"] == *key));
                    let source = receipt["actor"].as_str().unwrap_or_default();
                    for occurrence in &listed {
                        let Some(key) = occurrence["key"].as_str() else {
                            continue;
                        };
                        if refused.contains(key) || owed.contains_key(key) {
                            continue;
                        }
                        match post(&checks, source, places, occurrence, &readings) {
                            Some(request) => {
                                owed.insert(key.into(), request);
                            }
                            None if occurrence["told"] != true => eprintln!(
                                "Agent Company watch has no conversation for occurrence {key}; it waits on the board."
                            ),
                            None => (),
                        }
                    }
                    (sent, at) = (Some(readings), Instant::now());
                }
                // A report lost to an unreachable or uncertain controller is sent again next
                // round, since the set replaces itself; a refused one would be refused forever.
                Err(error) if !once && !error.to_string().contains("rejected") => {
                    eprintln!("Agent Company watch could not report: {error}");
                }
                Err(error) => return Err(error),
            }
        }
        // A post keeps its key and body, so one that was applied and lost in transit is a replay.
        for (key, request) in owed.clone() {
            match json_call(endpoint, Path::new(credential), "commands", Some(&request)) {
                Ok(_) => {
                    owed.remove(&key);
                }
                Err(error) => {
                    eprintln!("Agent Company watch could not post occurrence {key}: {error}");
                    if error.to_string().contains("rejected") {
                        owed.remove(&key);
                        refused.insert(key);
                    }
                }
            }
        }
        if once {
            return Ok(());
        }
        std::thread::sleep(Duration::from_secs(checks.every_seconds));
    }
}
