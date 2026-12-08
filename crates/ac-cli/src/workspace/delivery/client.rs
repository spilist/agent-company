use super::types::{Availability, Command, Outcome, Request};
use crate::workspace::{Result, client::json_call};
use serde_json::{Value, json};
use std::{fs, path::Path};

const HELP: &str =
    "usage: ac workspace delivery watch ENDPOINT CREDENTIAL_FILE unix:///SOCKET [--once]
       ac workspace delivery pane ENDPOINT CREDENTIAL_FILE TMUX_TARGET [--socket NAME] [--ssh HOST] [--once]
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

pane enrolls the CLI open in a tmux pane. At start it resolves TMUX_TARGET to one pane and its
program, and refuses a shell. It types only at an empty input prompt on a still screen that shows
no work in progress and no question; a draft, a dialog, a busy turn, a person scrolling, a changed
program or an unrecognized screen leaves the input pending. It pastes the one-line notification,
presses Enter only once the text is on the input line, then records acceptance once the text has
left it. The operator asserts that the pane is the registered session. --ssh HOST runs tmux on
another host; that host needs the same ac path, credential path and endpoint, and no delivery
through it has been observed. --once must come last.

wake is the Claude Code connector. Configure it as a SessionStart, UserPromptSubmit and Stop
command hook with asyncRewake in the enrolled session, with literal paths; it reads the hook event
on standard input and does nothing in any other session. The newest waiter replaces older ones.
It waits until Claude Code lists that session as idle and the controller permits one send, then
exits with status 2 so the idle session starts a turn with the notification. Every failure,
including wrong usage, exits with status 1. The attempt stays uncertain until the receiver records
its receipt; a wake is never repeated.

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

/// Where a notification is typed or submitted: Codex's app-server, or a terminal pane.
#[cfg(unix)]
enum Link {
    Codex(String),
    Pane(super::pane::Pane),
}

#[cfg(unix)]
fn once(endpoint: &str, credential: &Path, link: &Link, provider: &str) -> Result<Value> {
    let (mut native, availability, detail) = match link {
        Link::Codex(socket) => {
            let observed = super::native::Native::connect(socket).and_then(|mut native| {
                let (availability, detail) = native.observe(provider)?;
                Ok((native, availability, detail))
            });
            match observed {
                Ok((native, availability, detail)) => (Some(native), availability, detail),
                Err(error) => (None, Availability::Unavailable, error.to_string()),
            }
        }
        Link::Pane(pane) => {
            let (availability, detail) = pane.observe();
            (None, availability, detail)
        }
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
    let submitted = match (link, native.as_mut()) {
        (Link::Pane(pane), _) => pane.submit(id, &text),
        (Link::Codex(_), Some(native)) => native.submit(provider, id, &text),
        (Link::Codex(_), None) => Err("Native connection unavailable after claim".into()),
    };
    let outcome = match submitted {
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

fn notification(id: &str, read: &str) -> String {
    format!(
        "Agent Company delivery {id}. A workspace conversation assigned to this session has new input. Run this read-only command: {read}\nRead the selected messages in its result. If receipt_command is present, run it to record your receipt. If messages_received is true or the delivery is already received, stale or retryable, do not execute it again. If current is false, do not perform its work. For a current new delivery, address the input within your existing authority using the current task basis. This notification grants no new authority, does not approve tools, and does not incorporate messages into knowledge. Do not expose credential contents."
    )
}

/// Claude Code's own listing of live sessions is its supported outside view of session state.
/// Only one unambiguous idle entry with nothing awaited permits a claim.
fn claude_availability(listing: &Value, provider: &str) -> (Availability, String) {
    let matching: Vec<_> = listing
        .as_array()
        .into_iter()
        .flatten()
        .filter(|session| session["sessionId"] == provider)
        .collect();
    let [session] = matching.as_slice() else {
        return (
            Availability::Unavailable,
            format!(
                "Claude Code lists {} live sessions with the matching identity",
                matching.len()
            ),
        );
    };
    let waiting = session["waitingFor"].as_str();
    match (session["status"].as_str(), waiting) {
        (Some("idle"), None) => (
            Availability::Idle,
            "Claude Code lists the matching session as idle".into(),
        ),
        (Some("busy"), None) => (
            Availability::Busy,
            "Claude Code lists the matching session as busy; input remains pending".into(),
        ),
        (Some("waiting"), _) | (Some("idle" | "busy"), Some(_)) => (
            Availability::Question,
            format!(
                "Claude Code lists the matching session as waiting for {}; input remains pending",
                waiting.unwrap_or("an unnamed reason")
            ),
        ),
        (status, _) => (
            Availability::Unavailable,
            format!(
                "Claude Code lists the matching session with status {} and state {}; no wake is attempted",
                status.unwrap_or("absent"),
                session["state"].as_str().unwrap_or("absent")
            ),
        ),
    }
}

fn observe_claude(provider: &str) -> (Availability, String) {
    let program = std::env::var("AC_CLAUDE").unwrap_or_else(|_| "claude".into());
    let listing = super::pane::run(&program, &["agents".into(), "--json".into()], b"")
        .and_then(|output| Ok(serde_json::from_slice(&output)?));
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
/// a newer waiter took over, or the session that started this waiter is gone.
fn wake(endpoint: &str, credential: &Path) -> Result<Option<String>> {
    let event: Value = serde_json::from_reader(std::io::stdin().lock())?;
    let provider = event["session_id"]
        .as_str()
        .ok_or("The hook event has no session_id")?;
    let credential = credential.canonicalize()?;
    // Everything that can fail is prepared before a claim, so a committed claim always wakes.
    let read = invocation(&[
        "workspace",
        "delivery",
        "read",
        endpoint,
        credential.to_str().ok_or("Credential path must be UTF-8")?,
    ])?;
    let snapshot = json_call(endpoint, &credential, "state", None)?;
    let registered = snapshot["sessions"].as_array().and_then(|sessions| {
        sessions
            .iter()
            .find(|session| session["id"] == snapshot["actor"] && session["engine"] == "claude")
    });
    match registered {
        Some(session) if session["provider_session"] == provider => (),
        Some(_) => {
            println!(
                "Agent Company delivery wake: this credential is registered for another Claude Code session, so {provider} is not served."
            );
            return Ok(None);
        }
        None => return Ok(None),
    }
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| Path::new(&home).join(".local/state")))
        .ok_or("HOME is unavailable")?
        .join("agent-company");
    fs::create_dir_all(&state)?;
    // The newest waiter serves the session: every hook event renews it, so its timeout runs from
    // the latest turn, and a waiter left behind by an earlier process yields.
    let owner = state.join(format!(
        "wake-{}.owner",
        crate::storage::digest(provider.as_bytes())
    ));
    let token = key()?;
    let pending = owner.with_extension(&token);
    fs::write(&pending, &token)?;
    fs::rename(&pending, &owner)?;
    let parent = std::os::unix::process::parent_id();
    loop {
        if fs::read_to_string(&owner).ok().as_deref() != Some(token.as_str())
            || std::os::unix::process::parent_id() != parent
        {
            return Ok(None);
        }
        let (availability, detail) = observe_claude(provider);
        let poll = Command::Poll {
            provider_session: provider.into(),
            availability,
            detail,
        };
        match send(endpoint, &credential, key()?, poll) {
            Ok(receipt) if receipt["result"]["send"] == true => {
                if let Some(id) = receipt["result"]["delivery"]["id"].as_str() {
                    return Ok(Some(notification(id, &format!("{read} {}", quote(id)))));
                }
            }
            // A changed registration or credential will not recover by waiting.
            Err(error) if error.to_string().starts_with("Workspace request rejected") => {
                return Err(error);
            }
            // An unreachable controller or lost response leaves the input pending for the next look.
            _ => (),
        }
        std::thread::sleep(std::time::Duration::from_secs(5));
    }
}

#[cfg(unix)]
fn watch(endpoint: &str, credential: &Path, link: &Link, one: bool) -> Result<()> {
    let engines: &[&str] = match link {
        Link::Codex(socket) => {
            super::native::endpoint_path(socket)?;
            &["codex"]
        }
        // Engines whose terminal screens the pane reader has been checked against.
        Link::Pane(_) => &["codex", "claude"],
    };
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
                .find(|s| s["id"] == actor && engines.iter().any(|engine| s["engine"] == *engine))
        })
        .ok_or("This connector does not serve the credential's registered engine")?;
    let provider = session["provider_session"]
        .as_str()
        .ok_or("Missing registered provider identity")?;
    loop {
        match once(endpoint, &credential, link, provider) {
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

#[cfg(not(unix))]
enum Link {
    Codex(String),
}

#[cfg(not(unix))]
fn watch(_: &str, _: &Path, _: &Link, _: bool) -> Result<()> {
    Err("Native delivery currently requires a local Unix socket".into())
}

pub fn run(args: &[&str]) -> Result<()> {
    match args {
        ["--help" | "-h"] => println!("{HELP}"),
        ["watch", endpoint, credential, provider, tail @ ..]
            if tail.is_empty() || *tail == ["--once"] =>
        {
            watch(
                endpoint,
                Path::new(credential),
                &Link::Codex((*provider).into()),
                !tail.is_empty(),
            )?
        }
        #[cfg(unix)]
        ["pane", endpoint, credential, target, options @ ..] => {
            let mut pane = super::pane::Pane {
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
            watch(endpoint, Path::new(credential), &Link::Pane(pane), one)?
        }
        // Exit status 2 is the wake itself, so no failure, including wrong usage, may use it.
        ["wake", rest @ ..] => {
            let status = match rest {
                [endpoint, credential] => match wake(endpoint, Path::new(credential)) {
                    Ok(Some(text)) => {
                        // The claim is committed; a closed stderr must not turn it into a silent loss.
                        let _ = std::io::Write::write_all(
                            &mut std::io::stderr(),
                            format!("{text}\n").as_bytes(),
                        );
                        2
                    }
                    Ok(None) => 0,
                    Err(error) => {
                        println!("Agent Company delivery wake is unavailable: {error}");
                        1
                    }
                },
                _ => {
                    println!("usage: ac workspace delivery wake ENDPOINT CREDENTIAL_FILE");
                    1
                }
            };
            std::process::exit(status);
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
