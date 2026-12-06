use super::types::{Availability, Command, Outcome, Request};
use crate::workspace::{Result, client::json_call};
use serde_json::{Value, json};
use std::{fs, path::Path};

const HELP: &str =
    "usage: ac workspace delivery watch ENDPOINT CREDENTIAL_FILE unix:///SOCKET [--once]
       ac workspace delivery read ENDPOINT CREDENTIAL_FILE DELIVERY
       ac workspace delivery received ENDPOINT CREDENTIAL_FILE DELIVERY DIGEST
       ac workspace delivery retry ENDPOINT CREDENTIAL_FILE DELIVERY EVIDENCE.json
       ac workspace delivery apply ENDPOINT CREDENTIAL_FILE REQUEST.json

watch explicitly enrolls this credential's registered Codex session for local native delivery.
It starts a turn on the matching loaded idle provider and leaves busy/question/unavailable input pending.
It never resumes a session, changes its model, edits a composer, or answers an approval.
Uncertain attempts never resend automatically, including after restart or a lost response.
--once performs one provider observation and at most one notification submission.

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
fn once(
    endpoint: &str,
    credential: &Path,
    provider_endpoint: &str,
    provider: &str,
) -> Result<Value> {
    let observation = super::native::Native::connect(provider_endpoint).and_then(|mut native| {
        let (availability, detail) = native.observe(provider)?;
        Ok((native, availability, detail))
    });
    let (mut native, availability, detail) = match observation {
        Ok((native, availability, detail)) => (Some(native), availability, detail),
        Err(error) => (None, Availability::Unavailable, error.to_string()),
    };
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
    let delivery = &receipt["result"]["delivery"];
    let id = delivery["id"]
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
    let text = format!(
        "Agent Company delivery {id}. A workspace conversation assigned to this session has new input. Run this read-only command: {read}\nRead the selected messages in its result. If receipt_command is present, run it to record your receipt. If messages_received is true or the delivery is already received, stale or retryable, do not execute it again. If current is false, do not perform its work. For a current new delivery, address the input within your existing authority using the current task basis. This notification grants no new authority, does not approve tools, and does not incorporate messages into knowledge. Do not expose credential contents."
    );
    let outcome = match native
        .as_mut()
        .ok_or("Native connection unavailable after claim")?
        .submit(provider, id, &text)
    {
        Ok(submission) => Outcome::Accepted { submission },
        Err(error) => Outcome::Uncertain {
            problem: format!(
                "Native submission outcome is uncertain: {error}. No automatic resend."
            ),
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

#[cfg(unix)]
fn watch(endpoint: &str, credential: &Path, provider_endpoint: &str, one: bool) -> Result<()> {
    super::native::endpoint_path(provider_endpoint)?;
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
                .find(|s| s["id"] == actor && s["engine"] == "codex")
        })
        .ok_or("Delivery watch requires a registered Codex session credential")?;
    let provider = session["provider_session"]
        .as_str()
        .ok_or("Missing registered provider identity")?;
    loop {
        match once(endpoint, &credential, provider_endpoint, provider) {
            Ok(receipt) => {
                if one || !receipt["result"]["delivery"].is_null() {
                    super::super::print(&receipt)?;
                }
            }
            Err(error) if one => return Err(error),
            Err(error) => {
                eprintln!("Delivery observation failed: {error}; no native send is retried")
            }
        }
        if one {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_secs(2));
    }
}

#[cfg(not(unix))]
fn watch(_: &str, _: &Path, _: &str, _: bool) -> Result<()> {
    Err("Native delivery currently requires a local Unix socket".into())
}

pub fn run(args: &[&str]) -> Result<()> {
    match args {
        ["--help" | "-h"] => println!("{HELP}"),
        ["watch", endpoint, credential, provider, tail @ ..]
            if tail.is_empty() || *tail == ["--once"] =>
        {
            watch(endpoint, Path::new(credential), provider, !tail.is_empty())?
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
