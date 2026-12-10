use super::{generated, store as attempts};
use crate::{
    journal::store::validate_key,
    storage,
    workspace::{Result, client, credentials, store},
};
use ac_agents::{Agent, Hook};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    env, fs,
    io::Write,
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
        for thread in crate::workspace::threads::all(db, None)? {
            if thread.session.as_deref() == Some(&main) {
                validate_key(&thread.id)?;
                wanted.insert(thread.id, format!("{endpoint}\n{}\n", credential.display()));
            }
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
        if attempts::spoken(db, &waiting.thread, &session.id, limited)? {
            let named = validate_key(&session.provider_session).is_ok();
            if let (true, Ok(credential)) = (named, credentials::file(root, &session.id)) {
                let marker = format!("{own}{}\n", credential.display());
                wanted.insert(session.provider_session, marker);
            }
            owed.push(session.id);
        }
    }
    for recipient in super::super::terminal_followup::recipients(db)? {
        let session = store::load_session(db, &recipient)?;
        if ac_agents::agent(&session.engine).is_some_and(|agent| agent.limit().is_some())
            && validate_key(&session.provider_session).is_ok()
            && let Ok(credential) = credentials::file(root, &session.id)
        {
            wanted.insert(
                session.provider_session,
                format!("{own}{}\n", credential.display()),
            );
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
    let text = attempts::claim(&mut db, root, (actor, provider, None), known, Some(limit))?;
    let text = match text {
        Some((_, text)) => Some(text),
        None => super::super::terminal_followup::hand(&mut db, root, actor, provider, limit)?,
    };
    Ok(json!({"text": text}))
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
            Some("reply" | "resolve" | "show")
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
                use std::io::Read;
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

fn stop_limit(session: &str, identity: &str) -> bool {
    let Some(dir) = folder().and_then(|p| p.parent().map(|p| p.join("reply-stop"))) else {
        return false;
    };
    if storage::create_directory(&dir).is_err() {
        return false;
    }
    let path = dir.join(session);
    let Ok(mut file) = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
    else {
        return false;
    };
    if file.lock().is_err() {
        return false;
    }
    use std::io::{Read, Seek};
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

fn warning(reason: &str) -> String {
    format!("{}\n", json!({"systemMessage":reason}))
}

fn deny_source(reason: &str) -> String {
    format!(
        "{}\n",
        json!({"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":reason}})
    )
}

pub fn ask(agent: &dyn Agent, hook: &Hook, event: &Value) -> String {
    let run = || {
        let carried = generated::momentary(hook.subagent);
        validate_key(&hook.session).ok().filter(|()| carried)?;
        let marker = fs::read_to_string(folder()?.join(&hook.session)).ok()?;
        let mut marker_lines = marker.lines();
        let endpoint = marker_lines.next()?;
        let credential = marker_lines.next()?;
        let role = marker_lines.next();
        let marker_valid = !endpoint.is_empty()
            && !credential.is_empty()
            && matches!(role, None | Some("main"))
            && marker_lines.next().is_none();
        let is_main = role == Some("main");
        let marked_bash = agent.tool_context()
            && hook.moment == ac_agents::Moment::PreTool
            && event["tool_name"] == "Bash";
        if !marker_valid {
            return Some(if marked_bash {
                deny_source(
                    "Workspace hook marker is invalid; restore it before retrying this tool.",
                )
            } else {
                warning("Workspace hook marker is invalid; monitoring coverage is unknown.")
            });
        }
        let fenced_bash = is_main && marked_bash;
        let unavailable = |reason: &str| {
            if marked_bash {
                deny_source(reason)
            } else if is_main {
                warning(reason)
            } else {
                String::new()
            }
        };
        if hook.moment == ac_agents::Moment::PostTool {
            if is_main && agent.tool_context() {
                super::super::tool_hook::close(endpoint, credential.as_ref(), &hook.session, event);
            }
            return Some(String::new());
        }
        if is_main && !generated::debt_gate(true, escape_available()) {
            return Some(unavailable(
                "Workspace reply gate disabled: the ac on PATH cannot perform reply and resolve. Upgrade it before relying on the hook.",
            ));
        }
        let failure = || {
            unavailable(
                "Workspace source and reply controller or credential is unavailable; restore it before retrying this tool.",
            )
        };
        let query = || -> Option<Value> {
            let (http, url, key) =
                client::connection(endpoint, credential.as_ref(), "hook-replies", 2).ok()?;
            let mut response = http
                .post(&url)
                .header("authorization", &key)
                .send_json(json!({"session":hook.session}))
                .ok()?;
            if !response.status().is_success() {
                return None;
            }
            response.body_mut().read_json().ok()
        };
        let Some(response) = query() else {
            return Some(failure());
        };
        let Some(verified_main) = response["is_main"].as_bool() else {
            return Some(unavailable(
                "Workspace hook identity cannot be verified; restore the controller before retrying.",
            ));
        };
        if !super::super::generated::tool_hook_marker_allowed(verified_main == is_main, true) {
            return Some(unavailable(
                "Workspace hook marker does not match the current session role; restore the marker before retrying.",
            ));
        }
        let Some(owed) = response["owed"].as_array() else {
            return Some(failure());
        };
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
            return Some(unavailable(
                "Workspace reply gate disabled: a reply route is missing, ambiguous, or points elsewhere.",
            ));
        }
        let lines = owed
            .iter()
            .map(|item| {
                format!(
                    "{}: {} — ac workspace reply {} TEXT (or ac workspace resolve {} {} {} REASON)",
                    item["thread"].as_str().unwrap_or("?"),
                    item["body"].as_str().unwrap_or(""),
                    item["thread"].as_str().unwrap_or("?"),
                    item["thread"].as_str().unwrap_or("?"),
                    item["comment"].as_str().unwrap_or("?"),
                    item["digest"].as_str().unwrap_or("?")
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        if hook.moment == ac_agents::Moment::Stop {
            let identities: Vec<_> = owed
                .iter()
                .map(|item| (&item["thread"], &item["comment"], &item["digest"]))
                .collect();
            let identity = storage::digest(serde_json::to_string(&identities).ok()?.as_bytes());
            if owed.is_empty() {
                let _ = stop_limit(&hook.session, &identity);
            } else if !stop_limit(&hook.session, &identity) {
                return Some(warning(
                    "Workspace replies remain on the dashboard; Stop limit reached.",
                ));
            } else {
                return Some(format!(
                    "{}\n",
                    json!({"decision":"block", "reason":format!("Reply on the workspace page before ending the turn:\n{lines}")})
                ));
            }
        }
        if hook.moment == ac_agents::Moment::PreTool {
            if owed.iter().any(|item| item["old"] == true) && !safe_command(event) {
                return Some(format!(
                    "{}\n",
                    json!({"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":format!("Reply to overdue workspace messages first:\n{lines}")}})
                ));
            }
            return Some(if fenced_bash {
                let receipt =
                    super::super::tool_hook::register(endpoint, credential.as_ref(), hook, event);
                if super::super::generated::tool_hook_may_execute(receipt.is_ok()) {
                    receipt.unwrap_or_default()
                } else {
                    deny_source(&format!(
                        "Terminal input could not be registered: {}",
                        receipt.err().unwrap_or_else(|| "unknown error".into())
                    ))
                }
            } else {
                String::new()
            });
        }
        let (http, url, key) =
            client::connection(endpoint, credential.as_ref(), "hook-claims", 2).ok()?;
        let mut answer = http
            .post(&url)
            .header("authorization", &key)
            .send_json(json!({"session":hook.session}))
            .ok()?;
        let answer: Value = answer.body_mut().read_json().ok()?;
        Some(answer["text"].as_str().map_or_else(String::new, |text| {
            agent.render(hook.moment, None, Some(text))
        }))
    };
    run().unwrap_or_else(|| {
        let marker_exists = generated::momentary(hook.subagent)
            && validate_key(&hook.session).is_ok()
            && folder().is_some_and(
                |path| match fs::symlink_metadata(path.join(&hook.session)) {
                    Ok(_) => true,
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
                    Err(_) => true,
                },
            );
        if marker_exists {
            if agent.tool_context()
                && hook.moment == ac_agents::Moment::PreTool
                && event["tool_name"] == "Bash"
            {
                return deny_source(
                    "Workspace hook marker is unreadable; restore it before retrying this tool.",
                );
            }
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
