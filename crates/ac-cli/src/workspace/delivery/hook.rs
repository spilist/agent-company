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

pub fn ask(agent: &dyn Agent, hook: &Hook) -> String {
    let claim = || {
        let carried = generated::momentary(hook.subagent);
        validate_key(&hook.session).ok().filter(|()| carried)?;
        let marker = fs::read_to_string(folder()?.join(&hook.session)).ok()?;
        let (endpoint, credential) = marker.trim_end().split_once('\n')?;
        let call = client::connection(endpoint, credential.as_ref(), "hook-claims", 2);
        let (http, url, key) = call.ok()?;
        let claim = http.post(&url).header("authorization", &key);
        let mut answer = claim.send_json(json!({"session": hook.session})).ok()?;
        let answer: Value = answer.body_mut().read_json().ok()?;
        Some(agent.render(hook.moment, None, Some(answer["text"].as_str()?)))
    };
    claim().unwrap_or_default()
}
