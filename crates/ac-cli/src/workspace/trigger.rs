//! Triggers: a host observation becomes one comment per occurrence in a workspace conversation.
use super::{Result, client, generated::Command, types::ClientRequest};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    time::{Duration, Instant},
};

pub const HELP: &str = "usage: ac workspace trigger failed-units ENDPOINT CREDENTIAL_FILE CONVERSATION UNIT_PATTERN... [--once]

failed-units reports each failure of a matching systemd user unit as one comment in CONVERSATION.
The credential is a session registered for this trigger; its comments are automated events, not
the commander's input, and grant no authority. A conversation assigned to another session delivers
the comment to that session like any other input. One failure is one occurrence: its systemd
invocation identifies the request, so a retry, a restart or a second copy of this trigger cannot
report it twice. At most three new failures of one unit are reported per hour by one process; later
ones are counted on standard error until the hour passes. UNIT_PATTERN is a systemctl unit pattern
such as 'agent-company-*'; at least one is required. --once performs one observation.";

const PERIOD: Duration = Duration::from_secs(30);
const WINDOW: Duration = Duration::from_secs(3600);
const LIMIT: usize = 3;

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
        ])?;
        let property = |name: &str| {
            shown
                .lines()
                .find_map(|line| line.strip_prefix(name)?.strip_prefix('='))
                .unwrap_or("")
                .trim()
                .to_owned()
        };
        let invocation = property("InvocationID");
        let known = invocation.len() == 32 && invocation.chars().all(|c| c.is_ascii_hexdigit());
        if property("ActiveState") == "failed" && known {
            found.push(Failure {
                unit: unit.to_owned(),
                invocation,
                result: property("Result"),
                at: property("InactiveEnterTimestamp"),
            });
        }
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

fn watch(
    endpoint: &str,
    credential: &Path,
    thread: &str,
    patterns: &[&str],
    one: bool,
) -> Result<()> {
    let host = std::fs::read_to_string("/etc/hostname")
        .map_or_else(|_| "this host".to_owned(), |name| name.trim().to_owned());
    let mut reported = HashSet::new();
    let mut recent: HashMap<String, Vec<Instant>> = HashMap::new();
    let mut suppressed: HashMap<String, usize> = HashMap::new();
    loop {
        let round = failures(patterns).and_then(|found| {
            for failure in found {
                if reported.contains(&failure.invocation) {
                    continue;
                }
                let times = recent.entry(failure.unit.clone()).or_default();
                times.retain(|at| at.elapsed() < WINDOW);
                if times.len() >= LIMIT {
                    let count = suppressed.entry(failure.unit.clone()).or_default();
                    *count += 1;
                    eprintln!(
                        "{} failed again; {count} failures not reported within the hour",
                        failure.unit
                    );
                    reported.insert(failure.invocation);
                    continue;
                }
                let request = ClientRequest {
                    key: format!("trigger-failed-unit-{}", failure.invocation),
                    command: Command::Comment {
                        thread: thread.into(),
                        body: body(&failure, &host),
                        images: None,
                    },
                };
                let receipt = client::call(endpoint, credential, "commands", Some(&request))?;
                times.push(Instant::now());
                suppressed.remove(&failure.unit);
                reported.insert(failure.invocation);
                super::print(&receipt)?;
            }
            Ok(())
        });
        match round {
            Err(error) if one => return Err(error),
            Err(error) => eprintln!("Trigger observation failed: {error}; the next round retries"),
            Ok(()) => (),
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
