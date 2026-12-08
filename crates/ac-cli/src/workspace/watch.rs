use super::{Result, client::json_call, delivery::finish};
use serde_json::{Value, json};
use std::{
    path::Path,
    time::{Duration, Instant},
};

pub const HELP: &str = "usage: ac workspace watch ENDPOINT CREDENTIAL_FILE CHECKS.json [--once]

watch runs the checks in CHECKS.json and reports their current levels as this credential's
standing readings. It starts no turn and writes to no conversation: the board and
`ac workspace show` list the readings under `conditions`.

CHECKS.json: {\"every_seconds\": 60, \"valid_seconds\": 600,
              \"checks\": [{\"subject\": \"main branch\", \"command\": [\"sh\", \"-c\", \"...\"]}]}

A check is a command that prints at most one summary line and exits 0 when nothing needs
attention, 1 when something does, and anything else when it cannot tell. A check that cannot
start, exits otherwise or runs longer than ten seconds is reported as unknown. Checks must only
read. The set is reported when a level or summary changes and at least every half validity; if
this process stops, its readings turn unknown once the validity passes. valid_seconds is at
least twice every_seconds. --once runs the checks once, reports and exits.
Keep credential contents private. ENDPOINT is the existing /agent-company HTTP endpoint.";

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Check {
    subject: String,
    command: Vec<String>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Checks {
    every_seconds: u64,
    valid_seconds: u64,
    checks: Vec<Check>,
}

fn summary(output: &[u8]) -> String {
    String::from_utf8_lossy(output)
        .lines()
        .map(|line| line.replace(char::is_control, " ").trim().to_string())
        .find(|line| !line.is_empty())
        .unwrap_or_default()
        .chars()
        .take(300)
        .collect()
}

fn reading(check: &Check) -> Value {
    let (level, text) = match finish(&check.command[0], &check.command[1..], b"") {
        Ok((status, output, _)) => match status.code() {
            Some(0) => ("ok", summary(&output)),
            Some(1) => ("attention", summary(&output)),
            _ => ("unknown", format!("the check ended with {status}")),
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
    if !(5..=3600).contains(&checks.every_seconds)
        || checks.valid_seconds < 2 * checks.every_seconds
        || checks.valid_seconds > 86400
        || checks.checks.is_empty()
        || checks.checks.iter().any(|check| check.command.is_empty())
    {
        return Err(HELP.into());
    }
    let (mut sent, mut at, mut round) = (None, Instant::now(), 0_u64);
    loop {
        let readings: Vec<Value> = checks.checks.iter().map(reading).collect();
        let renew = at.elapsed() >= Duration::from_secs(checks.valid_seconds / 2);
        if sent.as_ref() != Some(&readings) || renew {
            round += 1;
            let key = format!(
                "watch-{}-{}-{round}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)?
                    .as_secs()
            );
            let request = json!({"key":key,"command":{"operation":"observe","valid_seconds":checks.valid_seconds,"readings":readings}});
            match json_call(endpoint, Path::new(credential), "commands", Some(&request)) {
                Ok(_) => (sent, at) = (Some(readings), Instant::now()),
                // A lost or refused report is sent again next round; the set replaces itself.
                Err(error) if !once => eprintln!("Agent Company watch could not report: {error}"),
                Err(error) => return Err(error),
            }
        }
        if once {
            return Ok(());
        }
        std::thread::sleep(Duration::from_secs(checks.every_seconds));
    }
}
