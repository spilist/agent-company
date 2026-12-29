use super::{
    generated, store as attempts,
    types::{Message, Notices},
};
use crate::{
    journal::store::validate_key,
    storage,
    threads::{connection, credentials, reply_config, session_list},
};
use ac_agents::Result;
use ac_sessions::fault::folder;
use rusqlite::Connection;
use std::{collections::BTreeMap, fs, path::Path, sync::Mutex};

pub type Targets = BTreeMap<String, Vec<Message>>;

pub enum Mark {
    Startup,
    Refresh,
    Dispatch,
}

static HELD_ROUTES: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn sync(
    folder: &Path,
    root: &Path,
    endpoint: &str,
    wanted: &BTreeMap<String, String>,
) -> std::io::Result<()> {
    storage::create_directory(folder)?;
    for entry in fs::read_dir(folder)? {
        let name = entry?.file_name();
        if !name.to_str().is_some_and(|name| wanted.contains_key(name))
            && let Ok(marker) = reply_config::read_regular(&folder.join(&name))
            && reply_config::owned_endpoint(root, marker.strip_suffix("main\n").unwrap_or(&marker))
                == Some(endpoint)
        {
            fs::remove_file(folder.join(name))?;
        }
    }
    for (name, marker) in wanted {
        let path = folder.join(name);
        if fs::read_to_string(&path).ok().as_ref() != Some(marker) {
            reply_config::write(folder, &path, marker)?;
        }
    }
    Ok(())
}

pub fn mark(
    db: &Connection,
    root: &Path,
    endpoint: &str,
    scope: Mark,
    notices: &Notices,
) -> Result<(BTreeMap<String, bool>, bool, Targets)> {
    let mut told = HELD_ROUTES.lock().map_err(|_| "Hook marker lock failed")?;
    let mut waiting = BTreeMap::new();
    let mut rows: BTreeMap<String, Vec<_>> = BTreeMap::new();
    let refresh_preserves_the_hook = !matches!(scope, Mark::Dispatch);
    for row in attempts::pending(db, None, attempts::View::Board { detail: true }, notices)? {
        if !refresh_preserves_the_hook || !row.commander.is_empty() {
            let held = waiting.entry(row.session.clone()).or_default();
            *held = generated::pending_commander(*held, !row.commander.is_empty());
        }
        rows.entry(row.session.clone()).or_default().push(row);
    }
    let targets: Targets = rows
        .into_iter()
        .map(|(id, rows)| (id, attempts::missed_messages(rows)))
        .collect();
    let (mut wanted, own) = (BTreeMap::new(), format!("{endpoint}\n"));
    let connected = connection::live(db)?;
    let mut settled = Vec::new();
    for (id, needs_hook) in &mut waiting {
        if attempts::ended(db, id)?
            && let Some(p) = attempts::receivers_of(db, Some(id))?.into_iter().next()
            && p.receiver == generated::Receiver::Unmatched
            && !p.missed.is_empty()
            && targets.get(id) == Some(&p.missed)
        {
            *needs_hook = false;
            settled.push(id.clone());
            continue;
        }
        let session = session_list::load_session(db, id)?;
        let limited =
            ac_agents::agent(&session.engine).is_some_and(|agent| agent.limit().is_some());
        *needs_hook = generated::hooked(
            *needs_hook,
            limited && !connected.values().any(|one| one == id),
        );
        if *needs_hook {
            let named = validate_key(&session.provider_session).is_ok();
            if let (true, Ok(credential)) = (named, credentials::file(root, &session.id)) {
                let marker = format!("{own}{}\n", credential.display());
                wanted.insert(session.provider_session, marker);
            }
        }
    }
    waiting.retain(|id, _| !settled.contains(id));
    let main = crate::threads::lifecycle::main_session(db)?;
    if let Some(main) = &main {
        let session = session_list::load_session(db, main)?;
        validate_key(&session.provider_session)?;
        let credential = credentials::file(root, &session.id)?;
        wanted.insert(
            session.provider_session,
            format!("{own}{}\nmain\n", credential.display()),
        );
    }
    let routes = reply_config::publish(
        db,
        root,
        endpoint,
        main.as_deref(),
        matches!(scope, Mark::Startup),
    );
    if main.is_some() {
        let held = routes?;
        if *told != held {
            eprintln!("Held reply routes: [{}]", held.join("; "));
            *told = held;
        }
    }
    let marked =
        folder("pending").is_some_and(|folder| sync(&folder, root, endpoint, &wanted).is_ok());
    Ok((waiting, marked, targets))
}
