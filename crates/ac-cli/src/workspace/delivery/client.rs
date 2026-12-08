use super::types::{Availability, Command, Outcome, Request};
use crate::workspace::{Result, client::json_call};
use serde_json::{Value, json};
use std::{fs, path::Path};

const HELP: &str =
    "usage: ac workspace delivery watch ENDPOINT CREDENTIAL_FILE unix:///SOCKET [--once]
       ac workspace delivery wake ENDPOINT CREDENTIAL_FILE
       ac workspace delivery read ENDPOINT CREDENTIAL_FILE DELIVERY
       ac workspace delivery received ENDPOINT CREDENTIAL_FILE DELIVERY DIGEST
       ac workspace delivery retry ENDPOINT CREDENTIAL_FILE DELIVERY EVIDENCE.json
       ac workspace delivery apply ENDPOINT CREDENTIAL_FILE REQUEST.json

watch explicitly enrolls this credential's registered Codex session for local native delivery.
It starts a turn on the matching loaded idle provider and leaves busy/question/unavailable input pending.
It never resumes a session, changes its model, edits a composer, or answers an approval.
Uncertain attempts never resend automatically, including after restart or a lost response.
--once performs one provider observation and at most one notification submission.

wake is the Claude Code connector. Configure it as a Stop and SessionStart command hook with
asyncRewake in the enrolled session; it reads the hook event on standard input and does nothing in
any other session. It waits until Claude Code lists that session as idle and the controller permits
one send, then exits with status 2 so the idle session starts a turn with the notification.
The attempt stays uncertain until the receiver records its receipt; a wake is never repeated.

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
    let (id, read) = claimed(&receipt, endpoint, credential)?;
    let id = id.as_str();
    let text = notification(id, &read);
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

fn notification(id: &str, read: &str) -> String {
    format!(
        "Agent Company delivery {id}. A workspace conversation assigned to this session has new input. Run this read-only command: {read}\nRead the selected messages in its result. If receipt_command is present, run it to record your receipt. If messages_received is true or the delivery is already received, stale or retryable, do not execute it again. If current is false, do not perform its work. For a current new delivery, address the input within your existing authority using the current task basis. This notification grants no new authority, does not approve tools, and does not incorporate messages into knowledge. Do not expose credential contents."
    )
}

/// Claude Code's own listing of live sessions is its supported outside view of session state.
fn claude_availability(listing: &Value, provider: &str) -> (Availability, String) {
    let session = listing
        .as_array()
        .into_iter()
        .flatten()
        .find(|session| session["sessionId"] == provider);
    match session.map(|session| (session["status"].as_str(), &session["waitingFor"])) {
        Some((Some("idle"), _)) => (
            Availability::Idle,
            "Claude Code lists the matching session as idle".into(),
        ),
        Some((Some("busy"), _)) => (
            Availability::Busy,
            "Claude Code lists the matching session as busy; input remains pending".into(),
        ),
        Some((Some("waiting"), reason)) => (
            Availability::Question,
            format!(
                "Claude Code lists the matching session as waiting for {}; input remains pending",
                reason.as_str().unwrap_or("an unnamed reason")
            ),
        ),
        _ => (
            Availability::Unavailable,
            "Claude Code does not list the matching session as live".into(),
        ),
    }
}

fn observe_claude(provider: &str) -> (Availability, String) {
    let program = std::env::var_os("AC_CLAUDE").unwrap_or_else(|| "claude".into());
    let listing = std::process::Command::new(program)
        .args(["agents", "--json"])
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|error| error.to_string())
        .and_then(|output| serde_json::from_slice(&output.stdout).map_err(|e| e.to_string()));
    match listing {
        Ok(listing) => claude_availability(&listing, provider),
        Err(error) => (
            Availability::Unavailable,
            format!("Claude Code session listing failed: {error}"),
        ),
    }
}

/// Runs inside the enrolled Claude Code session as a background hook and returns the
/// notification once the controller permits one send. `None` means this is not that session,
/// or another waiter already serves it.
fn wake(endpoint: &str, credential: &Path) -> Result<Option<String>> {
    let event: Value = serde_json::from_reader(std::io::stdin().lock())?;
    let provider = event["session_id"]
        .as_str()
        .ok_or("The hook event has no session_id")?;
    let credential = credential.canonicalize()?;
    let snapshot = json_call(endpoint, &credential, "state", None)?;
    let enrolled = snapshot["sessions"].as_array().is_some_and(|sessions| {
        sessions.iter().any(|session| {
            session["id"] == snapshot["actor"]
                && session["engine"] == "claude"
                && session["provider_session"] == provider
        })
    });
    if !enrolled {
        return Ok(None);
    }
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| Path::new(&home).join(".local/state")))
        .ok_or("HOME is unavailable")?
        .join("agent-company");
    fs::create_dir_all(&state)?;
    let digest = crate::storage::digest(provider.as_bytes());
    let lock = fs::File::create(state.join(format!("wake-{digest}.lock")))?;
    if lock.try_lock().is_err() {
        return Ok(None);
    }
    loop {
        let (availability, detail) = observe_claude(provider);
        let poll = Command::Poll {
            provider_session: provider.into(),
            availability,
            detail,
        };
        // An unreachable controller or a rejected poll leaves the input pending for the next look.
        if let Ok(receipt) = send(endpoint, &credential, key()?, poll)
            && receipt["result"]["send"] == true
        {
            let (id, read) = claimed(&receipt, endpoint, &credential)?;
            return Ok(Some(notification(&id, &read)));
        }
        std::thread::sleep(std::time::Duration::from_secs(5));
    }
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
        // Exit status 2 is the wake itself, so no failure may use it.
        ["wake", endpoint, credential] => match wake(endpoint, Path::new(credential)) {
            Ok(Some(text)) => {
                eprintln!("{text}");
                std::process::exit(2);
            }
            Ok(None) => (),
            Err(error) => {
                println!("Agent Company delivery wake is unavailable: {error}");
                std::process::exit(1);
            }
        },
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_listing_maps_only_the_matching_live_session() {
        let listing = json!([
            {"sessionId":"a","status":"idle"},
            {"sessionId":"b","status":"busy"},
            {"sessionId":"c","status":"waiting","waitingFor":"permission prompt"},
            {"sessionId":"d","state":"done"}
        ]);
        let observed = |id| claude_availability(&listing, id);
        assert_eq!(observed("a").0, Availability::Idle);
        assert_eq!(observed("b").0, Availability::Busy);
        assert_eq!(observed("c").0, Availability::Question);
        assert!(observed("c").1.contains("permission prompt"));
        assert_eq!(observed("d").0, Availability::Unavailable);
        assert_eq!(observed("absent").0, Availability::Unavailable);
        assert_eq!(
            claude_availability(&json!({}), "a").0,
            Availability::Unavailable
        );
    }
}
