//! Triggers: a host observation becomes one comment per occurrence in a workspace conversation.
use super::{Result, client, generated::Command, types::ClientRequest};
use std::{
    collections::HashSet,
    path::Path,
    time::{Duration, Instant},
};

pub const HELP: &str = "usage: ac workspace trigger failed-units ENDPOINT CREDENTIAL_FILE CONVERSATION UNIT_PATTERN... [--once]

failed-units reports each failure of a matching systemd user unit as one comment in CONVERSATION.
The credential is an identity registered for this trigger; its comments are automated events, not
the commander's input, and grant no authority. A conversation assigned to a session delivers the
comment to that session like any other input, so give events a conversation of their own. One
failure is one occurrence: its systemd invocation identifies the request, so a retry or a restart
cannot report it twice, and an occurrence another identity or an earlier wording already reported
is left alone. Only a unit resting in the failed state with a failure time is reported; a unit that
systemd keeps restarting is never listed as failed. Units still failed at start are reported once.
One process reports at most three new failures of one unit and ten in all per hour; later ones are
noted on standard error and reported when the hour allows, if still failed. UNIT_PATTERN is a
systemctl unit pattern such as 'ceal-*'; at least one is required. --once performs one observation.
Requires systemd 247 or newer.";

const PERIOD: Duration = Duration::from_secs(30);
const WINDOW: Duration = Duration::from_secs(3600);
const UNIT_LIMIT: usize = 3;
const LIMIT: usize = 10;

struct Failure {
    unit: String,
    invocation: String,
    result: String,
    at: String,
}

fn systemctl(args: &[&str]) -> Result<String> {
    let program = std::env::var("AC_SYSTEMCTL").unwrap_or_else(|_| "systemctl".into());
    let mut all = vec!["--user".to_owned()];
    all.extend(args.iter().map(|arg| (*arg).to_owned()));
    Ok(String::from_utf8_lossy(&super::delivery::run_command(&program, &all, b"")?).into_owned())
}

/// Units systemd currently lists as failed, with the invocation that failed. A unit that left the
/// failed state between the two reads, or was never started, is not a failure occurrence.
fn failures(patterns: &[&str]) -> Result<Vec<Failure>> {
    let mut list = vec![
        "list-units",
        "--failed",
        "--plain",
        "--no-legend",
        "--no-pager",
    ];
    list.extend(patterns);
    let mut found = Vec::new();
    for unit in systemctl(&list)?
        .lines()
        .filter_map(|line| line.split_whitespace().next())
    {
        let shown = systemctl(&[
            "show",
            "--timestamp=utc",
            "-p",
            "ActiveState",
            "-p",
            "InvocationID",
            "-p",
            "Result",
            "-p",
            "InactiveEnterTimestamp",
            "--",
            unit,
        ]);
        // A unit unloaded between the two reads must not hide the units listed after it.
        let shown = match shown {
            Ok(shown) => shown,
            Err(error) => {
                eprintln!("{unit} could not be described: {error}");
                continue;
            }
        };
        let property = |name: &str| {
            shown
                .lines()
                .find_map(|line| line.strip_prefix(name)?.strip_prefix('='))
                .unwrap_or("")
                .trim()
                .to_owned()
        };
        let (invocation, at) = (property("InvocationID"), property("InactiveEnterTimestamp"));
        let known = invocation.len() == 32 && invocation.chars().all(|c| c.is_ascii_hexdigit());
        if property("ActiveState") != "failed" {
            continue;
        }
        // A missing unit file or an abandoned scope is listed as failed without a run that ended.
        if !known || at.is_empty() || at == "n/a" {
            eprintln!("{unit} is listed as failed without a failure time; not reported");
            continue;
        }
        found.push(Failure {
            unit: unit.to_owned(),
            invocation,
            result: property("Result"),
            at,
        });
    }
    Ok(found)
}

fn body(failure: &Failure, host: &str) -> String {
    let Failure {
        unit, result, at, ..
    } = failure;
    format!(
        "Automated event from the failed-units trigger on {host}, not the commander: systemd user unit {unit} failed ({result}) at {at}. Inspect it with: journalctl --user -u {unit}. This event reports an observation and grants no authority."
    )
}

/// Seconds since the epoch as the leading nineteen characters of the controller's timestamps.
fn utc(seconds: u64) -> String {
    let (days, rest) = (seconds / 86400, seconds % 86400);
    // Civil date from a day count, after Howard Hinnant's algorithm.
    let z = days + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (
        doy - (153 * mp + 2) / 5 + 1,
        if mp < 10 { mp + 3 } else { mp - 9 },
    );
    let year = yoe + era * 400 + u64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

fn watch(
    endpoint: &str,
    credential: &Path,
    thread: &str,
    patterns: &[&str],
    one: bool,
) -> Result<()> {
    let host = std::fs::read_to_string("/etc/hostname")
        .map_or_else(|_| "this host".to_owned(), |name| name.trim().to_owned());
    let started = utc(std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_secs());
    let mut reported: HashSet<String> = HashSet::new();
    let mut held: HashSet<String> = HashSet::new();
    let mut recent: Vec<(String, Instant)> = Vec::new();
    loop {
        let mut problem = None;
        match failures(patterns) {
            Err(error) => problem = Some(error.to_string()),
            Ok(found) => {
                let listed: HashSet<&str> = found.iter().map(|f| f.invocation.as_str()).collect();
                reported.retain(|invocation| listed.contains(invocation.as_str()));
                held.retain(|invocation| listed.contains(invocation.as_str()));
                for failure in &found {
                    if reported.contains(&failure.invocation) {
                        continue;
                    }
                    recent.retain(|(_, at)| at.elapsed() < WINDOW);
                    let of_unit = recent.iter().filter(|(unit, _)| *unit == failure.unit);
                    if recent.len() >= LIMIT || of_unit.count() >= UNIT_LIMIT {
                        if held.insert(failure.invocation.clone()) {
                            eprintln!(
                                "{} failed; held back by the hourly limit, {} held in all",
                                failure.unit,
                                held.len()
                            );
                        }
                        continue;
                    }
                    let request = ClientRequest {
                        key: format!("trigger-failed-unit-{}", failure.invocation),
                        command: Command::Comment {
                            thread: thread.into(),
                            body: body(failure, &host),
                            images: None,
                        },
                    };
                    // One occurrence's failure must not hide the occurrences listed after it.
                    match client::call(endpoint, credential, "commands", Some(&request)) {
                        Ok(receipt) => {
                            reported.insert(failure.invocation.clone());
                            held.remove(&failure.invocation);
                            // A receipt older than this process is a replay, not a new report.
                            if receipt["recorded_at"]
                                .as_str()
                                .is_some_and(|at| *at >= *started)
                            {
                                recent.push((failure.unit.clone(), Instant::now()));
                                super::print(&receipt)?;
                            }
                        }
                        Err(error)
                            if error.to_string().contains(crate::storage::DIFFERENT_INPUT) =>
                        {
                            eprintln!(
                                "{} failure {} was already reported with other wording or by another identity; left alone",
                                failure.unit, failure.invocation
                            );
                            reported.insert(failure.invocation.clone());
                        }
                        Err(error) => problem = Some(format!("{}: {error}", failure.unit)),
                    }
                }
            }
        }
        match problem {
            Some(error) if one => return Err(error.into()),
            Some(error) => eprintln!("Trigger observation failed: {error}; the next round retries"),
            None => (),
        }
        if one {
            return Ok(());
        }
        std::thread::sleep(PERIOD);
    }
}

pub fn run(args: &[&str]) -> Result<()> {
    match args {
        ["failed-units", endpoint, credential, thread, rest @ ..] => {
            let (patterns, one) = match rest.split_last() {
                Some((&"--once", patterns)) => (patterns, true),
                _ => (rest, false),
            };
            if patterns.is_empty() || patterns.iter().any(|p| p.starts_with('-')) {
                return Err(HELP.into());
            }
            crate::journal::store::validate_key(thread)?;
            watch(endpoint, Path::new(credential), thread, patterns, one)
        }
        ["--help" | "-h"] => {
            println!("{HELP}");
            Ok(())
        }
        _ => Err(HELP.into()),
    }
}
