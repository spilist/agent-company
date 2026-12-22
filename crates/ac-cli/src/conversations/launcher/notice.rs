use crate::workspace::fault_memory;
use sha2_10::{Digest, Sha256};
use std::{
    env, fs,
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
};

pub(super) const STALE_NOTICE: &str = "context hook source stale";

fn session_key(session: &str) -> String {
    format!("{:x}", Sha256::digest(session.as_bytes()))
}

fn fault_path(
    runtime: &std::ffi::OsStr,
    provider: &str,
    session: &str,
    cwd: &Path,
    kind: &str,
) -> PathBuf {
    let place = format!(
        "{:x}",
        Sha256::digest(format!("{provider}\n{kind}\n{}", cwd.display()))
    );
    PathBuf::from(runtime)
        .join("agent-company/context-fault")
        .join(session_key(session))
        .join(place)
}

/// Where the hook says what it showed. Without one the hook records by itself.
pub(super) fn receipt() -> Option<tempfile::NamedTempFile> {
    let runtime = env::var_os("XDG_RUNTIME_DIR").filter(|dir| !dir.is_empty())?;
    let dir = PathBuf::from(runtime).join("agent-company/receipts");
    fs::create_dir_all(&dir).ok()?;
    tempfile::NamedTempFile::new_in(dir).ok()
}

pub(super) fn first_notice(
    provider: &str,
    session: Option<&str>,
    kind: &str,
    message: &str,
    tell: bool,
    record: bool,
) -> bool {
    let details: Vec<String> = (!message.is_empty())
        .then(|| message.to_owned())
        .into_iter()
        .collect();
    let unsaved = tell && !details.is_empty();
    let Some(session) = session.filter(|s| !s.is_empty()) else {
        return unsaved;
    };
    let Some(runtime) = env::var_os("XDG_RUNTIME_DIR").filter(|dir| !dir.is_empty()) else {
        return unsaved;
    };
    let Ok(cwd) = env::current_dir() else {
        return unsaved;
    };
    let path = fault_path(&runtime, provider, session, &cwd, kind);
    let Some(dir) = path.parent() else {
        return unsaved;
    };
    if unsaved && record && fs::create_dir_all(dir).is_err() {
        return unsaved;
    }
    let Ok(mut file) = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(unsaved && record)
        .truncate(false)
        .open(&path)
    else {
        return unsaved;
    };
    if file.lock().is_err() {
        return unsaved;
    }
    let mut old = String::new();
    if file.read_to_string(&mut old).is_err() {
        return unsaved;
    }
    let now = fault_memory::now();
    let (text, fresh) = fault_memory::settled(&old, "launch", kind, &details, false, tell, now);
    if record
        && old != text
        && (file.rewind().is_err()
            || file.write_all(text.as_bytes()).is_err()
            || file.set_len(text.len() as u64).is_err())
    {
        return unsaved;
    }
    !fresh.is_empty()
}

pub(crate) fn retire_session_state(session: &str) {
    let Some(runtime) = env::var_os("XDG_RUNTIME_DIR").filter(|dir| !dir.is_empty()) else {
        return;
    };
    let dir = PathBuf::from(runtime)
        .join("agent-company/context-fault")
        .join(session_key(session));
    let _ = fs::remove_dir_all(dir);
}
