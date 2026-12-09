use super::{
    generated::{self, Receiver},
    store as attempts,
};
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
    path::{Path, PathBuf},
};

fn folder() -> Option<PathBuf> {
    let runtime = env::var_os("XDG_RUNTIME_DIR").filter(|folder| !folder.is_empty())?;
    Some(PathBuf::from(runtime).join("agent-company/pending"))
}

fn limit(engine: &str) -> Option<u64> {
    ac_agents::agent(engine)?.limit()
}

fn sync(folder: &Path, wanted: &BTreeMap<String, String>) -> std::io::Result<()> {
    storage::create_directory(folder)?;
    for entry in fs::read_dir(folder)? {
        let name = entry?.file_name();
        if !name.to_str().is_some_and(|name| wanted.contains_key(name)) {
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
    let (mut owed, mut wanted) = (vec![], BTreeMap::new());
    for waiting in attempts::pending(db, None)? {
        let session = store::load_session(db, &waiting.session)?;
        let limited = limit(&session.engine).is_some();
        if attempts::spoken(db, &waiting.thread, &session.id, limited)? {
            let named = validate_key(&session.provider_session).is_ok();
            if let (true, Ok(credential)) = (named, credentials::file(root, &session.id)) {
                let marker = format!("{endpoint}\n{}\n", credential.display());
                wanted.insert(session.provider_session, marker);
            }
            owed.push(session.id);
        }
    }
    let marked = folder().is_some_and(|folder| sync(&folder, &wanted).is_ok());
    Ok((owed, marked))
}

pub fn hand(root: &Path, actor: &str, provider: &str) -> Result<Value> {
    let mut db = storage::database(&root.join("journal.sqlite3"))?;
    let engine = store::load_session(&db, actor)?.engine;
    let text = match limit(&engine) {
        limit @ Some(_) => {
            attempts::claim(&mut db, root, (actor, provider), Receiver::Ready, limit)?
        }
        None => None,
    };
    Ok(json!({"text": text.map(|(_, text)| text)}))
}

pub fn ask(agent: &dyn Agent, hook: &Hook) -> String {
    claim(agent, hook).unwrap_or_default()
}

fn claim(agent: &dyn Agent, hook: &Hook) -> Option<String> {
    let carried = generated::momentary(hook.moment == Moment::Stop, hook.subagent);
    validate_key(&hook.session).ok().filter(|()| carried)?;
    let marker = fs::read_to_string(folder()?.join(&hook.session)).ok()?;
    let (endpoint, credential) = marker.trim_end().split_once('\n')?;
    let claim = json!({"session": hook.session});
    let (http, url, key) =
        client::connection(endpoint, credential.as_ref(), "hook-claims", 2).ok()?;
    let mut answer = http
        .post(&url)
        .header("authorization", &key)
        .send_json(&claim)
        .ok()?;
    let answer: Value = answer.body_mut().read_json().ok()?;
    Some(agent.render(hook.moment, None, Some(answer["text"].as_str()?)))
}
