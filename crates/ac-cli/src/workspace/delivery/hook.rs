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
    path::{Path, PathBuf},
};

fn folder() -> Option<PathBuf> {
    let runtime = env::var_os("XDG_RUNTIME_DIR").filter(|folder| !folder.is_empty())?;
    Some(PathBuf::from(runtime).join("agent-company/pending"))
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
            fs::write(folder.join(name), marker)?;
        }
    }
    Ok(())
}

pub(super) fn mark(db: &Connection, root: &Path, endpoint: &str) -> Result<(Vec<String>, bool)> {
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
    let main = crate::workspace::lifecycle::main_session(db)?;
    for reply in crate::workspace::owed::all(db)? {
        if Some(&reply.session) != main.as_ref() {
            continue;
        }
        let session = store::load_session(db, &reply.session)?;
        if validate_key(&session.provider_session).is_ok()
            && let Ok(credential) = credentials::file(root, &session.id)
        {
            wanted.insert(
                session.provider_session,
                format!("{own}{}\n", credential.display()),
            );
        }
    }
    let marked = folder().is_some_and(|folder| sync(&folder, &own, &wanted).is_ok());
    Ok((owed, marked))
}

pub fn hand(root: &Path, actor: &str, provider: &str) -> Result<Value> {
    let mut db = storage::database(&root.join("journal.sqlite3"))?;
    let adapter = ac_agents::agent(&store::load_session(&db, actor)?.engine);
    let limit = adapter.and_then(|agent| agent.limit());
    let limit = limit.ok_or("This session's adapter has no mid-turn channel")?;
    let known = generated::Receiver::Ready;
    let text = attempts::claim(&mut db, root, (actor, provider), known, Some(limit))?;
    Ok(json!({"text": text.map(|(_, text)| text)}))
}

pub fn replies(root: &Path, actor: &str, provider: &str) -> Result<Value> {
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    let session = store::load_session(&db, actor)?;
    if session.provider_session != provider {
        return Err("The hook session does not match this credential".into());
    }
    if crate::workspace::lifecycle::main_session(&db)?.as_deref() != Some(actor) {
        return Ok(json!({"owed":[]}));
    }
    let mut entries = Vec::new();
    for reply in crate::workspace::owed::all(&db)? {
        if reply.session != actor {
            continue;
        }
        let age: Option<i64> = db.query_row(
            "SELECT unixepoch('now') - unixepoch(?1)",
            [&reply.recorded_at],
            |row| row.get(0),
        )?;
        entries.push(json!({"thread": reply.thread, "body": reply.body,
            "recorded_at": reply.recorded_at, "old": age.is_none_or(|age| age >= 180)}));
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
            Some("reply" | "resolve" | "show")
        )
    )
}

pub fn ask(agent: &dyn Agent, hook: &Hook, event: &Value) -> String {
    let run = || {
        let carried = generated::momentary(hook.subagent);
        validate_key(&hook.session).ok().filter(|()| carried)?;
        let marker = fs::read_to_string(folder()?.join(&hook.session)).ok()?;
        let (endpoint, credential) = marker.trim_end().split_once('\n')?;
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
        let response: Value = response.body_mut().read_json().ok()?;
        let owed = response["owed"].as_array()?;
        let lines = owed
            .iter()
            .map(|item| {
                format!(
                    "{}: {} — ac workspace reply {} TEXT (or resolve with a reason)",
                    item["thread"].as_str().unwrap_or("?"),
                    item["body"].as_str().unwrap_or(""),
                    item["thread"].as_str().unwrap_or("?")
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        if !owed.is_empty() && hook.moment == ac_agents::Moment::Stop {
            return Some(format!(
                "{}\n",
                json!({"decision":"block", "reason":format!("Reply on the workspace page before ending the turn:\n{lines}")})
            ));
        }
        if hook.moment == ac_agents::Moment::PreTool {
            if owed.iter().any(|item| item["old"] == true) && !safe_command(event) {
                return Some(format!(
                    "{}\n",
                    json!({"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":format!("Reply to overdue workspace messages first:\n{lines}")}})
                ));
            }
            return Some(String::new());
        }
        let (http, url, key) =
            client::connection(endpoint, credential.as_ref(), "hook-claims", 2).ok()?;
        let mut answer = http
            .post(&url)
            .header("authorization", &key)
            .send_json(json!({"session":hook.session}))
            .ok()?;
        let answer: Value = answer.body_mut().read_json().ok()?;
        Some(agent.render(hook.moment, None, Some(answer["text"].as_str()?)))
    };
    run().unwrap_or_default()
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
