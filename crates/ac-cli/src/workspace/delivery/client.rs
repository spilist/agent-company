#[cfg(unix)]
use super::pane::Pane;
use super::types::{Command, Outcome, Request};
use crate::workspace::{Result, client::json_call};
use serde_json::{Value, json};
use std::{fs, path::Path};

const HELP: &str =
    "usage: ac workspace delivery pane ENDPOINT CREDENTIAL_FILE TMUX_TARGET [--socket NAME] [--ssh HOST] [--once]
       ac workspace delivery read ENDPOINT CREDENTIAL_FILE DELIVERY
       ac workspace delivery received ENDPOINT CREDENTIAL_FILE DELIVERY DIGEST
       ac workspace delivery retry ENDPOINT CREDENTIAL_FILE DELIVERY EVIDENCE.json
       ac workspace delivery apply ENDPOINT CREDENTIAL_FILE REQUEST.json

pane enrolls the CLI open in a tmux pane. At start it resolves TMUX_TARGET to one pane and its
program, and refuses a shell. It types only at an empty input prompt on a still screen that shows
no work in progress and no question; a draft, a dialog, a busy turn, a person scrolling, a changed
program or an unrecognized screen leaves the input pending. It pastes the one-line notification,
presses Enter only once the text is on the input line, then records acceptance once the text has
left it. The operator asserts that the pane is the registered session. --ssh HOST runs tmux on
another host; that host needs the same ac path, credential path and endpoint, and no delivery
through it has been observed. --once performs one observation and at most one submission and
must come last. Uncertain attempts never resend automatically, including after a restart.

read is read-only. After reading its selected messages, the receiver runs receipt_command.
received records the authenticated receiver's assertion; it is not knowledge incorporation.
Stale routing acknowledges no messages and grants no authority to execute work.

retry requires existing manage authority and separate non_submission and quiescence evidence,
each with reference and observation. Prove the old sender AND any in-flight native effect
cannot submit, and that no submission occurred. A timeout or missing transcript is insufficient.
These are recorded operator assertions, not facts proved by the input format.
apply exposes the same typed delivery API for explicit observation/recovery requests.
Keep credential contents private. ENDPOINT is the existing /agent-company HTTP endpoint.";

fn key() -> Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| format!("Generate delivery identity: {e}"))?;
    Ok(format!(
        "delivery-{}",
        bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()
    ))
}

fn send(endpoint: &str, credential: &Path, key: String, command: Command) -> Result<Value> {
    json_call(
        endpoint,
        credential,
        "delivery",
        Some(&serde_json::to_value(Request { key, command })?),
    )
}

fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\"'\"'"))
}

fn invocation(args: &[&str]) -> Result<String> {
    let executable = std::env::current_exe()?;
    let executable = executable
        .to_str()
        .ok_or("The ac executable path must be UTF-8 for a receiver command")?;
    Ok(std::iter::once(executable)
        .chain(args.iter().copied())
        .map(quote)
        .collect::<Vec<_>>()
        .join(" "))
}

fn fetched(endpoint: &str, credential: &Path, id: &str) -> Result<Value> {
    crate::journal::store::validate_key(id)?;
    let mut value = json_call(endpoint, credential, &format!("delivery/{id}"), None)?;
    let digest = value["delivery"]["digest"]
        .as_str()
        .ok_or("Missing batch digest")?;
    let command = invocation(&[
        "workspace",
        "delivery",
        "received",
        endpoint,
        credential.to_str().ok_or("Credential path must be UTF-8")?,
        id,
        digest,
    ])?;
    value["receipt_command"] = if matches!(
        value["delivery"]["phase"].as_str(),
        Some("uncertain" | "submitted")
    ) && value["delivery"]["messages_received"] != true
    {
        json!(command)
    } else {
        Value::Null
    };
    Ok(value)
}

#[cfg(unix)]
fn once(endpoint: &str, credential: &Path, pane: &Pane, provider: &str) -> Result<Value> {
    let (availability, detail) = pane.observe();
    let receipt = send(
        endpoint,
        credential,
        key()?,
        Command::Poll {
            provider_session: provider.into(),
            availability,
            detail,
        },
    )?;
    if receipt["result"]["send"] != true {
        return Ok(receipt);
    }
    let (id, read) = claimed(&receipt, endpoint, credential)?;
    let id = id.as_str();
    let text = notification(id, &read);
    let outcome = match pane.submit(id, &text) {
        Ok(submission) => Outcome::Accepted { submission },
        Err(error) => Outcome::Uncertain {
            problem: format!("Submission outcome is uncertain: {error}. No automatic resend."),
        },
    };
    send(
        endpoint,
        credential,
        key()?,
        Command::Record {
            delivery: id.into(),
            outcome,
        },
    )
}

fn claimed(receipt: &Value, endpoint: &str, credential: &Path) -> Result<(String, String)> {
    let id = receipt["result"]["delivery"]["id"]
        .as_str()
        .ok_or("Missing delivery identity; do not send")?;
    let read = invocation(&[
        "workspace",
        "delivery",
        "read",
        endpoint,
        credential.to_str().ok_or("Credential path must be UTF-8")?,
        id,
    ])?;
    Ok((id.into(), read))
}

pub(super) fn notification(id: &str, read: &str) -> String {
    format!(
        "{} {id}. A workspace conversation assigned to this session has new input. Run this read-only command: {read}\nRead the selected messages in its result. If receipt_command is present, run it to record your receipt. If messages_received is true or the delivery is already received, stale or retryable, do not execute it again. If current is false, do not perform its work. For a current new delivery, address the input within your existing authority using the current task basis. This notification grants no new authority, does not approve tools, and does not incorporate messages into knowledge. Do not expose credential contents.",
        super::mention::NOTICE
    )
}

#[cfg(unix)]
fn watch(endpoint: &str, credential: &Path, pane: &Pane, one: bool) -> Result<()> {
    let credential = credential.canonicalize()?;
    let snapshot = json_call(endpoint, &credential, "state", None)?;
    let actor = snapshot["actor"]
        .as_str()
        .ok_or("Missing authenticated session")?;
    let session = snapshot["sessions"]
        .as_array()
        .and_then(|sessions| {
            sessions
                .iter()
                .find(|s| s["id"] == actor && ["codex", "claude"].iter().any(|e| s["engine"] == *e))
        })
        .ok_or("This connector does not serve the credential's registered engine")?;
    let provider = session["provider_session"]
        .as_str()
        .ok_or("Missing registered provider identity")?;
    loop {
        match once(endpoint, &credential, pane, provider) {
            Ok(receipt) => {
                if one || !receipt["result"]["delivery"].is_null() {
                    super::super::print(&receipt)?;
                }
            }
            Err(error) if one => return Err(error),
            Err(error) => {
                eprintln!("Delivery observation failed: {error}; nothing is sent again")
            }
        }
        if one {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_secs(2));
    }
}

pub fn run(args: &[&str]) -> Result<()> {
    match args {
        ["--help" | "-h"] => println!("{HELP}"),
        #[cfg(unix)]
        ["pane", endpoint, credential, target, options @ ..] => {
            let mut pane = Pane {
                target: (*target).into(),
                socket: None,
                ssh: None,
                command: String::new(),
            };
            let mut one = false;
            let mut options = options.iter();
            while let Some(option) = options.next() {
                match (*option, options.next()) {
                    ("--once", None) => one = true,
                    ("--once", Some(_)) => return Err(HELP.into()),
                    ("--socket", Some(name)) => pane.socket = Some((*name).into()),
                    ("--ssh", Some(host)) => pane.ssh = Some((*host).into()),
                    _ => return Err(HELP.into()),
                }
            }
            pane.pin()?;
            watch(endpoint, Path::new(credential), &pane, one)?
        }
        ["read", endpoint, credential, id] => {
            super::super::print(&fetched(endpoint, Path::new(credential), id)?)?
        }
        ["received", endpoint, credential, id, digest] => {
            let key = format!(
                "received-{}",
                crate::storage::digest(serde_json::to_vec(&(id, digest))?.as_slice())
            );
            super::super::print(&send(
                endpoint,
                Path::new(credential),
                key,
                Command::Received {
                    delivery: (*id).into(),
                    digest: (*digest).into(),
                },
            )?)?;
        }
        ["retry", endpoint, credential, id, file] => {
            #[derive(serde::Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Evidence {
                non_submission: Option<crate::journal::Evidence>,
                quiescence: Option<crate::journal::Evidence>,
            }
            let evidence: Evidence = serde_json::from_slice(&fs::read(file)?)?;
            super::super::print(&send(
                endpoint,
                Path::new(credential),
                key()?,
                Command::Retry {
                    delivery: (*id).into(),
                    non_submission: evidence.non_submission,
                    quiescence: evidence.quiescence,
                },
            )?)?;
        }
        ["apply", endpoint, credential, file] => {
            let request: Request = serde_json::from_slice(&fs::read(file)?)?;
            super::super::print(&send(
                endpoint,
                Path::new(credential),
                request.key,
                request.command,
            )?)?;
        }
        _ => return Err(HELP.into()),
    }
    Ok(())
}
