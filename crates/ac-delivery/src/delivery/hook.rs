use super::{
    generated, store as attempts,
    types::{Channel, Checks},
};
use crate::{
    journal::store::validate_key,
    storage,
    threads::{reply_config, session_list},
};
use ac_agents::file_lock::FileLock;
use ac_agents::{Agent, Hook, Moment, Result};
use ac_sessions::fault::{
    Faults, Limit, folder, remember, reply_file, try_reply_file, with_notice,
};
use serde_json::{Value, json};
use std::{fs, path::Path, time::Duration};

mod capability;
mod request;
use capability::escape_available;
pub use request::{connection, validate_endpoint};

pub fn hand(root: &Path, actor: &str, provider: &str, checks: &Checks) -> Result<Value> {
    let mut db = storage::database(&root.join("journal.sqlite3"))?;
    let adapter = ac_agents::agent(&session_list::load_session(&db, actor)?.engine);
    let limit = adapter.and_then(|agent| agent.limit());
    let limit = limit.ok_or("This session's adapter has no mid-turn channel")?;
    let known = generated::Receiver::Ready;
    let channel = Channel::Hook(limit);
    let text = attempts::claim(
        &mut db,
        root,
        (actor, provider, None),
        None,
        known,
        channel,
        checks,
    )?;
    Ok(json!({"text": text.map(|(_, text, _)| text)}))
}

pub fn replies(root: &Path, actor: &str, provider: &str, peer_replies: bool) -> Result<Value> {
    let conn = storage::read_database(&root.join("journal.sqlite3"))?;
    let db = conn.unchecked_transaction()?;
    let session = session_list::load_session(&db, actor)?;
    if session.provider_session != provider {
        return Err("The hook session does not match this credential".into());
    }
    if crate::threads::lifecycle::main_session(&db)?.as_deref() != Some(actor) {
        return Ok(json!({"owed":[]}));
    }
    let installed = fs::metadata(root.join("reply-hook-installed"))
        .and_then(|m| m.modified())
        .ok();
    let grace = installed
        .and_then(|at| at.elapsed().ok())
        .is_none_or(|age| age < Duration::from_secs(180));
    let mut entries = Vec::new();
    for reply in crate::threads::owed::for_session(&db, actor)? {
        // Older hooks prescribe an untargeted reply, which could clear commander input.
        if !peer_replies && reply.actor != "commander" {
            continue;
        }
        let age: Option<i64> = db.query_row(
            "SELECT unixepoch('now') - unixepoch(?1)",
            [&reply.recorded_at],
            |row| row.get(0),
        )?;
        entries.push(json!({"actor":reply.actor, "thread": reply.thread, "comment": reply.comment, "digest": reply.digest, "body": reply.body,
            "recorded_at": reply.recorded_at, "old": !grace && age.is_none_or(|age| age >= 180)}));
    }
    Ok(json!({"owed":entries}))
}

const OVERDUE_REPLY_FORM: &str = "While a commander message is overdue, only one plain `ac workspace reply|resolve|ask|show ...` command runs. Quote the text in single quotes, which keep every character including ; ( ) $ \" and newlines (write a single quote as '\\''), or in double quotes without an unescaped $ or backtick. Do not add a second command, pipe, redirection or substitution, for example: ac workspace reply THREAD 'Done; checked (twice).'";

fn literal_words_of_one_simple_command(command: &str) -> Option<Vec<String>> {
    if command.contains('\0') {
        return None;
    }
    let (mut words, mut word, mut chars) = (Vec::new(), None::<String>, command.chars());
    while let Some(c) = chars.next() {
        match c {
            ' ' | '\t' => words.extend(word.take()),
            '\'' => {
                let word = word.get_or_insert_default();
                loop {
                    match chars.next()? {
                        '\'' => break,
                        c => word.push(c),
                    }
                }
            }
            '"' => {
                let word = word.get_or_insert_default();
                loop {
                    match chars.next()? {
                        '"' => break,
                        '$' | '`' => return None,
                        '\\' => match chars.next()? {
                            '\n' => return None,
                            c @ ('$' | '`' | '"' | '\\') => word.push(c),
                            c => word.extend(['\\', c]),
                        },
                        c => word.push(c),
                    }
                }
            }
            '\\' => match chars.next()? {
                '\n' | '\r' => return None,
                c => word.get_or_insert_default().push(c),
            },
            '=' if word.is_none() => return None,
            c if !c.is_ascii() || c.is_ascii_alphanumeric() || "-_./:@+,=".contains(c) => {
                word.get_or_insert_default().push(c);
            }
            _ => return None,
        }
    }
    words.extend(word);
    Some(words)
}

fn safe_command(event: &Value) -> bool {
    if event["tool_name"].as_str() != Some("Bash") {
        return false;
    }
    let Some(command) = event["tool_input"]["command"].as_str() else {
        return false;
    };
    literal_words_of_one_simple_command(command).is_some_and(|words| {
        let mut words = words.iter().map(String::as_str);
        matches!(
            (words.next(), words.next(), words.next()),
            (
                Some("ac"),
                Some("workspace"),
                Some("reply" | "ask" | "resolve" | "show")
            )
        )
    })
}

pub fn ask(agent: &dyn Agent, hook: &Hook, event: &Value) -> (String, Box<dyn FnOnce()>) {
    let warning = |reason: &str| agent.hook_warning(hook, event, reason);
    if !generated::momentary(hook.subagent) || validate_key(&hook.session).is_err() {
        return (String::new(), Box::new(|| {}));
    }
    let heard_at_stop = hook.moment == Moment::Stop && event["stop_hook_active"] != true;
    let silent_stop = hook.moment == Moment::Stop && !heard_at_stop;
    let marker_path = || folder("pending").map(|dir| dir.join(&hook.session));
    let faults = Faults::observe(&hook.session, heard_at_stop, silent_stop);
    let limited = std::cell::Cell::new(false);
    let run = || {
        let marker = fs::read_to_string(marker_path()?).ok()?;
        let mut marker_lines = marker.lines();
        let endpoint = marker_lines.next()?;
        let credential = marker_lines.next()?;
        let is_main = marker_lines.next() == Some("main");
        faults.settle("marker", &[]);
        if is_main && generated::debt_gate(true, escape_available()) {
            faults.settle("path", &[]);
        } else if is_main {
            if faults.settle("path", &[String::new()]).is_empty() {
                return Some(String::new());
            }
            return Some(warning(
                "Workspace reply gate disabled: the ac on PATH cannot perform reply and resolve. Upgrade it before relying on the hook.",
            ));
        }
        // Lock before reading the list so a slower hook cannot restore an older snapshot.
        // Contention skips only the hint. Every hook must still check overdue replies.
        let hint = if hook.moment == Moment::PreTool
            && generated::track_replies(is_main, agent.pre_tool_context())
        {
            try_reply_file("reply-hint", &hook.session)
        } else {
            None
        };
        // A persistent outage must not charge every tool call the restart wait. Stop still waits.
        let error = is_main
            .then(|| reply_file("reply-error", &hook.session))
            .flatten();
        let recover = is_main
            && (hook.moment == Moment::Stop
                || error
                    .as_ref()
                    .is_some_and(|f| f.metadata().is_ok_and(|m| m.len() == 0)));
        let query =
            |route, payload| request::hook(endpoint, credential.as_ref(), route, payload, recover);
        let response = query(
            "hook-replies",
            json!({"session":hook.session,"peer_replies":true}),
        )
        .and_then(|r| {
            if r["owed"].is_array() {
                Ok(r)
            } else {
                Err("Controller response lacks a reply list.".into())
            }
        });
        // Suppress only repeated notices. Every call still checks for replies.
        if is_main && let Some(Ok(file)) = error.map(FileLock::attempt) {
            let _ = remember(file, response.as_ref().err().map_or("", String::as_str));
        }
        let response = match response {
            Ok(r) => {
                faults.settle("outage", &[]);
                r
            }
            Err(reason) if is_main => {
                let told = !faults
                    .settle("outage", std::slice::from_ref(&reason))
                    .is_empty();
                let text = format!("Reply check skipped. {reason}");
                return Some(if !told {
                    String::new()
                } else if hook.moment == Moment::Stop && reason == request::TIMED_OUT {
                    agent.render(hook.moment, Some(&text), None)
                } else {
                    warning(&text)
                });
            }
            Err(_) => return Some(String::new()),
        };
        let owed = response["owed"].as_array()?;
        let routed = |item: &&Value| {
            let Some(thread) = item["thread"].as_str() else {
                return false;
            };
            reply_config::read(thread).is_ok_and(|(route, key)| {
                route == endpoint
                    && fs::canonicalize(key)
                        .ok()
                        .zip(fs::canonicalize(credential).ok())
                        .is_some_and(|(a, b)| a == b)
            })
        };
        let (owed, held): (Vec<&Value>, Vec<&Value>) = owed.iter().partition(routed);
        let mut held: Vec<String> = held
            .iter()
            .map(|item| item["thread"].as_str().unwrap_or("?").to_owned())
            .collect();
        held.sort();
        held.dedup();
        let fresh = faults.settle_held(&held);
        let notice = (!fresh.is_empty()).then(|| {
            format!(
                "Workspace reply gate disabled for {}: a reply route is missing, ambiguous, or points elsewhere. Those messages are held, not answered from here; other replies are unaffected.",
                held.join(", ")
            )
        });
        let gate = || -> Option<String> {
            let lines = || {
                owed
            .iter()
            .map(|item| {
                let field = |name: &str| item[name].as_str().unwrap_or("?");
                let (thread, comment, digest) = (field("thread"), field("comment"), field("digest"));
                let body = item["body"].as_str().unwrap_or("");
                match item["actor"].as_str().filter(|actor| *actor != "commander") {
                    Some(actor) => format!("Peer request from {actor}: {body} — ac workspace reply --to {thread} {comment} {digest} TEXT (or ac workspace resolve {thread} {comment} {digest} REASON)"),
                    None => format!("{thread}: {body} — ac workspace reply {thread} TEXT (or ac workspace resolve {thread} {comment} {digest} REASON); to ask a decision use ac workspace ask {thread} TEXT (ask needs manage, or work on the task the caller owns with affected targets inside it, replacing only its own question)"),
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
            };
            let identity = || {
                let identities: Vec<_> = owed
                    .iter()
                    .map(|item| (&item["thread"], &item["comment"], &item["digest"]))
                    .collect();
                Some(storage::digest(&serde_json::to_vec(&identities).ok()?))
            };
            if hook.moment == Moment::Stop {
                let identity = identity()?;
                let unanswered: Vec<String> = owed
                    .iter()
                    .map(|item| format!("{} {}", item["comment"], item["digest"]))
                    .collect();
                let limit = faults.stop_limit(&hook.session, &identity, &unanswered);
                if !owed.is_empty() {
                    let text = "Workspace replies remain on the dashboard; Stop limit reached.";
                    return Some(match limit {
                        Limit::Tell => agent.render(hook.moment, Some(text), None),
                        Limit::Quiet => {
                            limited.set(true);
                            String::new()
                        }
                        Limit::Block => format!(
                            "{}\n",
                            json!({"decision":"block", "reason":format!("Reply on the workspace page before ending the turn:\n{}\n{OVERDUE_REPLY_FORM}", lines())})
                        ),
                    });
                }
            }
            if hook.moment == Moment::PreTool {
                if owed.iter().any(|item| {
                    item["old"] == true && item["actor"].as_str().is_none_or(|a| a == "commander")
                }) {
                    if safe_command(event) {
                        return Some(String::new());
                    }
                    return Some(format!(
                        "{}\n",
                        json!({"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":format!("Reply to overdue workspace messages first:\n{}\n{OVERDUE_REPLY_FORM}", lines())}})
                    ));
                }
                if let Some(file) = hint
                    && generated::reply_hint(
                        !owed.is_empty(),
                        faults.hint(file, &identity()?, !owed.is_empty()),
                    )
                {
                    let hint = if owed
                        .iter()
                        .any(|item| item["actor"].as_str().is_some_and(|a| a != "commander"))
                    {
                        "Read owed_replies in ac workspace show ENDPOINT KEY as main. For peer requests use ac workspace reply --to THREAD COMMENT DIGEST TEXT. Answer commander messages separately with ac workspace reply THREAD TEXT."
                    } else {
                        "Read owed_replies in ac workspace show ENDPOINT KEY as main and answer with ac workspace reply THREAD TEXT."
                    };
                    return Some(agent.render(hook.moment, None, Some(hint)));
                }
                return Some(String::new());
            }
            if !generated::hooked(true, agent.limit().is_some()) {
                return Some(String::new());
            }
            let answer = match query("hook-claims", json!({"session":hook.session})) {
                Ok(r) => {
                    faults.settle("input", &[]);
                    r
                }
                Err(reason) => {
                    if faults
                        .settle("input", std::slice::from_ref(&reason))
                        .is_empty()
                    {
                        return Some(String::new());
                    }
                    let text = format!("Workspace input check failed. {reason}");
                    return Some(if hook.moment == Moment::Stop {
                        agent.render(hook.moment, Some(&text), None)
                    } else {
                        warning(&text)
                    });
                }
            };
            Some(answer["text"].as_str().map_or_else(String::new, |text| {
                agent.render(hook.moment, None, Some(text))
            }))
        };
        let output = gate()?;
        Some(match notice {
            None => output,
            Some(text) if limited.get() && output.is_empty() => {
                agent.render(hook.moment, Some(&text), None)
            }
            Some(text) if output.is_empty() => warning(&text),
            Some(text) => with_notice(&output, &text),
        })
    };
    let output = run().unwrap_or_else(|| {
        if marker_path().is_some_and(|path| path.exists()) {
            if faults.settle("marker", &[String::new()]).is_empty() {
                return String::new();
            }
            return warning("Workspace reply gate disabled: the hook marker is unreadable.");
        }
        String::new()
    });
    (output, Box::new(move || faults.delivered()))
}

#[cfg(test)]
mod tests;
