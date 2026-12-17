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
    let dir = folder("replies")
        .ok_or("No reply route; set AC_WORKSPACE_ENDPOINT and AC_SESSION_CREDENTIAL")?
        .join(thread);
    let guard = fs::File::open(&dir)
        .map_err(|_| "No reply route; set AC_WORKSPACE_ENDPOINT and AC_SESSION_CREDENTIAL")?;
    guard.try_lock_shared()?;
    let entries = fs::read_dir(dir)?;
    let mut route = None;
    for entry in entries {
        let contents = fs::read_to_string(entry?.path())?;
        let (endpoint, credential) = contents
            .trim_end()
            .split_once('\n')
            .ok_or("Invalid reply route")?;
        if endpoint.is_empty() || credential.is_empty() || credential.contains('\n') {
            return Err("Invalid reply route".into());
        }
        if route.is_some() {
            return Err(
                "Ambiguous reply route; set AC_WORKSPACE_ENDPOINT and AC_SESSION_CREDENTIAL".into(),
            );
        }
        route = Some((endpoint.to_owned(), credential.to_owned()));
    }
    route
        .ok_or_else(|| "No reply route; set AC_WORKSPACE_ENDPOINT and AC_SESSION_CREDENTIAL".into())
}

pub(super) fn publish(
    db: &Connection,
    root: &Path,
    endpoint: &str,
    main: Option<&str>,
    startup: bool,
) -> Result<()> {
    let directory = folder("replies").ok_or("No runtime directory for reply routing")?;
    storage::create_directory(&directory)?;
    let name = storage::digest(endpoint.as_bytes());
    let mut wanted = BTreeMap::new();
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
        let dir = directory.join(thread);
        let path = dir.join(&name);
        let current = fs::read_to_string(&path).ok().as_ref() == Some(&content);
        if current && (!startup || fs::read_dir(&dir)?.nth(1).is_none()) {
            continue;
        }
        storage::create_directory(&dir)?;
        if !dir.symlink_metadata()?.is_dir() {
            return Err("Expected a reply directory".into());
        }
        let guard = fs::File::open(&dir)?;
        guard.try_lock()?;
        // Keep both claims across a crash. A lone foreign route could accept
        // the next answer. On startup finish even an unchanged publication.
        if !current {
            write(&directory, &path, &content)?;
        }
        retire_previous(root, &dir, &name)?;
    }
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
        if entry.file_name() == name || !entry.file_type()?.is_file() {
            continue;
        }
        let Ok(text) = fs::read_to_string(entry.path()) else {
            continue;
        };
        if let Some(old) = owned(root, &text)
            && entry.file_name() == storage::digest(old.as_bytes()).as_str()
        {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

fn owned<'a>(root: &Path, text: &'a str) -> Option<&'a str> {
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
