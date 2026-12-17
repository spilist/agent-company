use super::{generated, store as attempts, types::Channel};
use crate::{
    journal::store::validate_key,
    storage,
    workspace::{Result, client, credentials, store},
};
use ac_agents::{Agent, Hook, Moment};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    env, fs,
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Mutex,
    time::{Duration, Instant},
};

static MARK_LOCK: Mutex<()> = Mutex::new(());

fn folder() -> Option<PathBuf> {
    let runtime = env::var_os("XDG_RUNTIME_DIR").filter(|folder| !folder.is_empty())?;
    Some(PathBuf::from(runtime).join("agent-company/pending"))
}

fn replace(path: &Path, content: &str) -> std::io::Result<()> {
    if fs::read_to_string(path).ok().as_deref() == Some(content) {
        return Ok(());
    }
    let parent = path
        .parent()
        .ok_or_else(|| std::io::Error::other("Missing marker directory"))?;
    storage::create_directory(parent)?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    temporary.write_all(content.as_bytes())?;
    temporary.persist(path).map_err(|e| e.error)?;
    Ok(())
}

fn reply_routes(db: &Connection, root: &Path, endpoint: &str) -> Result<()> {
    let Some(runtime) = env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) else {
        return Err("No runtime directory for reply routing".into());
    };
    let directory = PathBuf::from(runtime).join("agent-company/replies");
    storage::create_directory(&directory)?;
    let name = storage::digest(endpoint.as_bytes());
    let main = crate::workspace::lifecycle::main_session(db)?;
    let mut wanted = BTreeMap::new();
    if let Some(main) = main {
        let credential = credentials::file(root, &main)?;
        let assigned = db
            .prepare("SELECT id FROM workspace_threads WHERE session=?1")?
            .query_map([&main], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let owed = crate::workspace::owed::all(db)?;
        let requests = owed.iter().filter(|r| r.session == main).map(|r| &r.thread);
        let route = format!("{endpoint}\n{}\n", credential.display());
        for thread in assigned.iter().chain(requests) {
            validate_key(thread)?;
            wanted.insert(thread.clone(), route.clone());
        }
    }
    for entry in fs::read_dir(&directory)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let thread = entry.file_name().to_string_lossy().into_owned();
        if !wanted.contains_key(&thread) {
            let path = entry.path().join(&name);
            if fs::read_to_string(&path).is_ok_and(|s| s.starts_with(&format!("{endpoint}\n"))) {
                fs::remove_file(path)?;
                let _ = fs::remove_dir(entry.path());
            }
        }
    }
    for (thread, content) in wanted {
        replace(&directory.join(thread).join(&name), &content)?;
    }
    Ok(())
}

fn sync(folder: &Path, own: &str, wanted: &BTreeMap<String, String>) -> std::io::Result<()> {
    storage::create_directory(folder)?;
    for entry in fs::read_dir(folder)? {
        let name = entry?.file_name();
        let ours =
            fs::read_to_string(folder.join(&name)).is_ok_and(|marker| marker.starts_with(own));
        if ours && !name.to_str().is_some_and(|name| wanted.contains_key(name)) {
            fs::remove_file(folder.join(name))?;
        }
    }
    for (name, marker) in wanted {
        if fs::read_to_string(folder.join(name)).ok().as_ref() != Some(marker) {
            replace(&folder.join(name), marker)?;
        }
    }
    Ok(())
}

pub(in crate::workspace) fn mark(
    db: &Connection,
    root: &Path,
    endpoint: &str,
) -> Result<(Vec<String>, bool)> {
    let _guard = MARK_LOCK.lock().map_err(|_| "Hook marker lock failed")?;
    let (mut owed, mut wanted, own) = (vec![], BTreeMap::new(), format!("{endpoint}\n"));
    for waiting in attempts::pending(db, None)? {
        let session = store::load_session(db, &waiting.session)?;
        let limited =
            ac_agents::agent(&session.engine).is_some_and(|agent| agent.limit().is_some());
        if generated::hooked(!waiting.commander.is_empty(), limited) {
            let named = validate_key(&session.provider_session).is_ok();
            if let (true, Ok(credential)) = (named, credentials::file(root, &session.id)) {
                let marker = format!("{own}{}\n", credential.display());
                wanted.insert(session.provider_session, marker);
            }
            owed.push(session.id);
        }
    }
    if let Some(main) = crate::workspace::lifecycle::main_session(db)? {
        let session = store::load_session(db, &main)?;
        validate_key(&session.provider_session)?;
        let credential = credentials::file(root, &session.id)?;
        wanted.insert(
            session.provider_session,
            format!("{own}{}\nmain\n", credential.display()),
        );
    }
    let marked = folder().is_some_and(|folder| sync(&folder, &own, &wanted).is_ok());
    if crate::workspace::lifecycle::main_session(db)?.is_some() {
        reply_routes(db, root, endpoint)?;
    } else if folder().is_some() {
        let _ = reply_routes(db, root, endpoint);
    }
    Ok((owed, marked))
}

pub fn hand(root: &Path, actor: &str, provider: &str) -> Result<Value> {
    let mut db = storage::database(&root.join("journal.sqlite3"))?;
    let adapter = ac_agents::agent(&store::load_session(&db, actor)?.engine);
    let limit = adapter.and_then(|agent| agent.limit());
    let limit = limit.ok_or("This session's adapter has no mid-turn channel")?;
    let known = generated::Receiver::Ready;
    let channel = Channel::Hook(limit);
    let text = attempts::claim(&mut db, root, (actor, provider, None), known, channel)?;
    Ok(json!({"text": text.map(|(_, text)| text)}))
}

pub fn replies(root: &Path, actor: &str, provider: &str, peer_replies: bool) -> Result<Value> {
    let conn = storage::read_database(&root.join("journal.sqlite3"))?;
    let db = conn.unchecked_transaction()?;
    let session = store::load_session(&db, actor)?;
    if session.provider_session != provider {
        return Err("The hook session does not match this credential".into());
    }
    if crate::workspace::lifecycle::main_session(&db)?.as_deref() != Some(actor) {
        return Ok(json!({"owed":[]}));
    }
    let installed = fs::metadata(root.join("reply-hook-installed"))
        .and_then(|m| m.modified())
        .ok();
    let grace = installed
        .and_then(|at| at.elapsed().ok())
        .is_none_or(|age| age < Duration::from_secs(180));
    let mut entries = Vec::new();
    for reply in crate::workspace::owed::all(&db)? {
        // Older hooks prescribe an untargeted reply, which could clear commander input.
        if reply.session != actor || (!peer_replies && reply.actor != "commander") {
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

fn safe_command(event: &Value) -> bool {
    if event["tool_name"].as_str() != Some("Bash") {
        return false;
    }
    let Some(command) = event["tool_input"]["command"].as_str() else {
        return false;
    };
    if command.contains([
        ';', '|', '&', '`', '$', '>', '<', '\n', '\r', '\\', '(', ')',
    ]) {
        return false;
    }
    let mut words = command.split_whitespace();
    matches!(
        (words.next(), words.next(), words.next()),
        (
            Some("ac"),
            Some("workspace"),
            Some("reply" | "ask" | "resolve" | "show")
        )
    )
}

fn escape_available() -> bool {
    let Ok(mut child) = Command::new("ac")
        .args(["workspace", "hook-capabilities"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let deadline = Instant::now() + Duration::from_millis(500);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let mut text = String::new();
                return status.success()
                    && child.stdout.take().is_some_and(|mut output| {
                        output.read_to_string(&mut text).is_ok()
                            && text.trim() == "workspace-reply-resolve-v1"
                    });
            }
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    }
}

fn reply_file(directory: &str, session: &str) -> Option<fs::File> {
    let dir = folder()?.parent()?.join(directory);
    storage::create_directory(&dir).ok()?;
    fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join(session))
        .ok()
}

fn remember(mut file: fs::File, identity: &str) -> std::io::Result<bool> {
    let mut previous = String::new();
    file.read_to_string(&mut previous)?;
    if previous == identity {
        return Ok(false);
    }
    file.rewind()?;
    file.write_all(identity.as_bytes())?;
    file.set_len(identity.len() as u64)?;
    Ok(true)
}

fn stop_limit(session: &str, identity: &str) -> bool {
    let Some(mut file) = reply_file("reply-stop", session) else {
        return false;
    };
    if file.lock().is_err() {
        return false;
    }
    let mut old = String::new();
    if file.read_to_string(&mut old).is_err() {
        return false;
    }
    let (last, count) = old.trim().split_once(' ').unwrap_or(("", "0"));
    let count = if last == identity {
        count.parse::<u32>().unwrap_or(0)
    } else {
        0
    };
    let next = count.saturating_add(1).min(4);
    if file.set_len(0).is_err()
        || file.rewind().is_err()
        || writeln!(file, "{identity} {next}").is_err()
    {
        return false;
    }
    count < 3
}

pub fn ask(agent: &dyn Agent, hook: &Hook, event: &Value) -> String {
    let warning = |reason: &str| agent.hook_warning(hook, event, reason);
    let run = || {
        let carried = generated::momentary(hook.subagent);
        validate_key(&hook.session).ok().filter(|()| carried)?;
        let marker = fs::read_to_string(folder()?.join(&hook.session)).ok()?;
        let mut marker_lines = marker.lines();
        let endpoint = marker_lines.next()?;
        let credential = marker_lines.next()?;
        let is_main = marker_lines.next() == Some("main");
        if is_main && !generated::debt_gate(true, escape_available()) {
            return Some(warning(
                "Workspace reply gate disabled: the ac on PATH cannot perform reply and resolve. Upgrade it before relying on the hook.",
            ));
        }
        // Lock before reading the list so a slower hook cannot restore an older snapshot.
        // Contention skips only the hint. Every hook must still check overdue replies.
        let hint = if hook.moment == Moment::PreTool
            && generated::track_replies(is_main, agent.pre_tool_context())
        {
            reply_file("reply-hint", &hook.session).filter(|file| file.try_lock().is_ok())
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
            |route, payload| client::hook(endpoint, credential.as_ref(), route, payload, recover);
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
        let changed = is_main
            && error
                .filter(|f| f.try_lock().is_ok())
                .and_then(|f| remember(f, response.as_ref().err().map_or("", String::as_str)).ok())
                .unwrap_or(true);
        let response = match response {
            Ok(r) => r,
            Err(reason) if is_main && (changed || hook.moment == Moment::Stop) => {
                return Some(warning(&format!("Reply check skipped. {reason}")));
            }
            Err(_) => return Some(String::new()),
        };
        let owed = response["owed"].as_array()?;
        let routes_work = owed.iter().all(|item| {
            let Some(thread) = item["thread"].as_str() else {
                return false;
            };
            crate::workspace::reply_config::read(thread).is_ok_and(|(route, key)| {
                route == endpoint
                    && fs::canonicalize(key)
                        .ok()
                        .zip(fs::canonicalize(credential).ok())
                        .is_some_and(|(a, b)| a == b)
            })
        });
        if !routes_work {
            return Some(warning(
                "Workspace reply gate disabled: a reply route is missing, ambiguous, or points elsewhere.",
            ));
        }
        let lines = || {
            owed
            .iter()
            .map(|item| {
                if let Some(actor) = item["actor"].as_str().filter(|actor| *actor != "commander") {
                    let thread = item["thread"].as_str().unwrap_or("?");
                    let comment = item["comment"].as_str().unwrap_or("?");
                    let digest = item["digest"].as_str().unwrap_or("?");
                    let body = item["body"].as_str().unwrap_or("");
                    return format!("Peer request from {actor}: {body} — ac workspace reply --to {thread} {comment} {digest} TEXT (or ac workspace resolve {thread} {comment} {digest} REASON)");
                }
                format!(
                    "{}: {} — ac workspace reply {} TEXT (or ac workspace resolve {} {} {} REASON); to ask a decision use ac workspace ask {} TEXT (ask needs manage)",
                    item["thread"].as_str().unwrap_or("?"),
                    item["body"].as_str().unwrap_or(""),
                    item["thread"].as_str().unwrap_or("?"),
                    item["thread"].as_str().unwrap_or("?"),
                    item["comment"].as_str().unwrap_or("?"),
                    item["digest"].as_str().unwrap_or("?"),
                    item["thread"].as_str().unwrap_or("?")
                )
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
            if owed.is_empty() {
                let _ = stop_limit(&hook.session, &identity);
            } else if !stop_limit(&hook.session, &identity) {
                return Some(agent.render(
                    hook.moment,
                    Some("Workspace replies remain on the dashboard; Stop limit reached."),
                    None,
                ));
            } else {
                return Some(format!(
                    "{}\n",
                    json!({"decision":"block", "reason":format!("Reply on the workspace page before ending the turn:\n{}", lines())})
                ));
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
                    json!({"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":format!("Reply to overdue workspace messages first:\n{}", lines())}})
                ));
            }
            if let Some(file) = hint
                && generated::reply_hint(
                    !owed.is_empty(),
                    remember(file, &identity()?).unwrap_or(false),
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
            Ok(r) => r,
            Err(reason) => {
                return Some(warning(&format!("Workspace input check failed. {reason}")));
            }
        };
        Some(answer["text"].as_str().map_or_else(String::new, |text| {
            agent.render(hook.moment, None, Some(text))
        }))
    };
    run().unwrap_or_else(|| {
        let marker_exists = generated::momentary(hook.subagent)
            && validate_key(&hook.session).is_ok()
            && folder().is_some_and(|path| path.join(&hook.session).exists());
        if marker_exists {
            return warning("Workspace reply gate disabled: the hook marker is unreadable.");
        }
        String::new()
    })
}

#[cfg(test)]
mod reply_hook_tests {
    use super::*;

    #[test]
    fn only_plain_workspace_reply_resolution_or_show_can_bypass_overdue_gate() {
        for command in [
            "ac workspace reply t 'hello'",
            "ac workspace ask t 'decide?'",
            "ac workspace resolve t why",
            "ac workspace show",
        ] {
            assert!(safe_command(
                &json!({"tool_name":"Bash","tool_input":{"command":command}})
            ));
        }
        for command in [
            "ac workspace reply t x; rm -rf x",
            "ac workspace show $(whoami)",
            "ac workspace show\nls",
            "ac workspace apply x",
            "echo ac workspace show",
        ] {
            assert!(!safe_command(
                &json!({"tool_name":"Bash","tool_input":{"command":command}})
            ));
        }
        assert!(!safe_command(&json!({"tool_name":"Read", "tool_input":{}})));
    }
}
