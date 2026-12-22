use super::{Result, credentials};
use crate::{journal::store::validate_key, storage};
use rusqlite::Connection;
use std::{
    collections::BTreeMap,
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

pub(super) fn folder(name: &str) -> Option<PathBuf> {
    let runtime = env::var_os("XDG_RUNTIME_DIR").filter(|folder| !folder.is_empty())?;
    Some(PathBuf::from(runtime).join("agent-company").join(name))
}

pub(super) fn retire_session(session: &str) {
    if validate_key(session).is_ok() {
        for name in ["reply-fault", "reply-error", "reply-stop", "reply-hint"] {
            if let Some(dir) = folder(name) {
                let _ = fs::remove_file(dir.join(session));
            }
        }
    }
    crate::conversations::retire_session_state(session);
}

fn open_directory(dir: &Path) -> Result<fs::File> {
    if !dir.symlink_metadata()?.is_dir() {
        return Err("Expected a reply directory".into());
    }
    Ok(fs::File::open(dir)?)
}

/// The controller publishes one route per main-owned conversation. Never guess when
/// more than one controller claims the same thread.
pub(super) fn read(thread: &str) -> Result<(String, String)> {
    match (
        env::var("AC_WORKSPACE_ENDPOINT"),
        env::var("AC_SESSION_CREDENTIAL"),
    ) {
        (Ok(endpoint), Ok(credential)) => return Ok((endpoint, credential)),
        (Err(env::VarError::NotPresent), Err(env::VarError::NotPresent)) => {}
        _ => {
            return Err(
                "Set both AC_WORKSPACE_ENDPOINT and AC_SESSION_CREDENTIAL, or neither".into(),
            );
        }
    }
    validate_key(thread)?;
    let missing = "No reply route; set AC_WORKSPACE_ENDPOINT and AC_SESSION_CREDENTIAL";
    let dir = folder("replies").ok_or(missing)?.join(thread);
    let guard = open_directory(&dir).map_err(|_| missing)?;
    guard.try_lock_shared()?;
    let mut entries = fs::read_dir(dir)?;
    let path = entries.next().transpose()?.ok_or(missing)?.path();
    if entries.next().transpose()?.is_some() {
        return Err(
            "Ambiguous reply route; set AC_WORKSPACE_ENDPOINT and AC_SESSION_CREDENTIAL".into(),
        );
    }
    let contents = read_regular(&path)?;
    let (endpoint, credential) = contents
        .trim_end()
        .split_once('\n')
        .ok_or("Invalid reply route")?;
    if endpoint.is_empty()
        || credential.is_empty()
        || credential.contains('\n')
        || !named(&path, endpoint)
    {
        return Err("Invalid reply route".into());
    }
    Ok((endpoint.to_owned(), credential.to_owned()))
}

pub(super) fn publish(
    db: &Connection,
    root: &Path,
    endpoint: &str,
    main: Option<&str>,
    startup: bool,
) -> Result<Vec<String>> {
    let directory = folder("replies").ok_or("No runtime directory for reply routing")?;
    storage::create_directory(&directory)?;
    let name = storage::digest(endpoint.as_bytes());
    let mut wanted = BTreeMap::new();
    let mut held = Vec::new();
    if let Some(main) = main {
        let credential = credentials::file(root, main)?;
        let assigned = db
            .prepare("SELECT id FROM workspace_threads WHERE session=?1")?
            .query_map([main], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let owed = super::owed::all(db)?;
        let requests = owed.iter().filter(|r| r.session == main).map(|r| &r.thread);
        let route = format!("{endpoint}\n{}\n", credential.display());
        for thread in assigned.iter().chain(requests) {
            match validate_key(thread) {
                Ok(_) => drop(wanted.insert(thread.clone(), route.clone())),
                Err(error) => held.push(format!("{thread}: {error}")),
            }
        }
    }
    for entry in fs::read_dir(&directory)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let thread = entry.file_name().to_string_lossy().into_owned();
        if !wanted.contains_key(&thread)
            && let Err(error) = retire_thread(root, &entry.path(), &name)
        {
            held.push(format!("{thread}: {error}"));
        }
    }
    for (thread, content) in wanted {
        if let Err(error) = publish_thread(root, &directory, &name, &thread, &content, startup) {
            held.push(format!("{thread}: {error}"));
        }
    }
    Ok(held)
}

fn retire_thread(root: &Path, dir: &Path, name: &str) -> Result<()> {
    let path = dir.join(name);
    if owned_route(root, &path) {
        let guard = open_directory(dir)?;
        guard.try_lock()?;
        if owned_route(root, &path) {
            fs::remove_file(path)?;
            let _ = fs::remove_dir(dir);
        }
    }
    Ok(())
}

fn publish_thread(
    root: &Path,
    directory: &Path,
    name: &str,
    thread: &str,
    content: &str,
    startup: bool,
) -> Result<()> {
    let dir = directory.join(thread);
    let path = dir.join(name);
    let current = read_regular(&path).is_ok_and(|text| text == content);
    if current && !startup {
        return Ok(());
    }
    storage::create_directory(&dir)?;
    let guard = open_directory(&dir)?;
    if current && fs::read_dir(&dir)?.nth(1).is_none() {
        return Ok(());
    }
    guard.try_lock()?;
    // Keep both claims across a crash. A lone foreign route could accept
    // the next answer. On startup finish even an unchanged publication.
    if !current {
        // The kernel can give us a different store's former port.
        match path.symlink_metadata() {
            Ok(_) if !owned_route(root, &path) => {
                return Err(
                    "Cannot replace a reply route of unknown or different ownership".into(),
                );
            }
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => (),
        }
        write(directory, &path, content)?;
    }
    retire_previous(root, &dir, name)?;
    Ok(())
}

// Readers count every entry in a thread. Stage the complete replacement
// outside it, then publish it in one rename.
pub(super) fn write(stage: &Path, path: &Path, content: &str) -> std::io::Result<()> {
    let mut temporary = tempfile::NamedTempFile::new_in(stage)?;
    temporary.write_all(content.as_bytes())?;
    temporary.persist(path).map(drop).map_err(|e| e.error)
}

fn retire_previous(root: &Path, dir: &Path, name: &str) -> std::io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_name() != name && owned_route(root, &entry.path()) {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

pub(super) fn read_regular(path: &Path) -> Result<String> {
    let file = storage::open_regular(path, false)?;
    Ok(std::io::read_to_string(file)?)
}

fn named(path: &Path, endpoint: &str) -> bool {
    path.file_name() == Some(storage::digest(endpoint.as_bytes()).as_ref())
}

fn owned_route(root: &Path, path: &Path) -> bool {
    read_regular(path)
        .is_ok_and(|text| owned_endpoint(root, &text).is_some_and(|endpoint| named(path, endpoint)))
}

pub(super) fn owned_endpoint<'a>(root: &Path, text: &'a str) -> Option<&'a str> {
    let (endpoint, key) = text.strip_suffix('\n')?.split_once('\n')?;
    let address = endpoint
        .strip_prefix("http://")?
        .strip_suffix("/agent-company")?
        .parse::<std::net::SocketAddr>()
        .ok()?;
    let id = Path::new(key)
        .strip_prefix(root.join("credentials"))
        .ok()?
        .file_stem()?
        .to_str()?;
    let expected = credentials::path(root, Some(id)).ok()?;
    (address.ip().is_loopback() && expected.as_os_str() == key).then_some(endpoint)
}

pub(super) fn command(args: &[&str], thread: &str, body: &str) -> serde_json::Value {
    match args {
        ["reply", "--promise", _, source, deadline, _] => {
            serde_json::json!({"operation":"promise","thread":thread,"source":source,"deadline":deadline,"body":body})
        }
        ["reply", "--promise", _, source, digest, deadline, _] => {
            serde_json::json!({"operation":"promise","thread":thread,"source":source,"reply_digest":digest,"deadline":deadline,"body":body})
        }
        ["reply", "--request", _, _] => {
            serde_json::json!({"operation":"comment", "thread":thread, "body":body, "request_reply":true})
        }
        ["reply", "--to", _, source, digest, _] => {
            serde_json::json!({"operation":"comment", "thread":thread, "body":body, "in_reply_to":source, "reply_digest":digest})
        }
        ["reply", "--decline", _, source, digest, reason, _] => {
            serde_json::json!({"operation":"comment", "thread":thread, "body":body, "in_reply_to":source, "reply_digest":digest, "outcome":"declined", "reason":reason})
        }
        ["reply", _, _] => {
            serde_json::json!({"operation":"comment", "thread":thread, "body":body})
        }
        ["resolve", _, source, digest, _] => {
            serde_json::json!({"operation":"resolve_reply", "thread":thread, "source":source, "digest":digest, "reason":body})
        }
        _ => unreachable!(),
    }
}
