use sha2_10::{Digest, Sha256};
use std::{
    env, fs,
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
};

pub(super) const STALE_NOTICE: &str = "context hook source stale";

pub(super) fn event_session(event: Option<&str>) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(event?).ok()?;
    let session = value["session_id"].as_str().filter(|s| !s.is_empty())?;
    Some(session.to_owned())
}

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

pub(super) fn first_notice(
    provider: &str,
    session: Option<&str>,
    kind: &str,
    message: &str,
    record: bool,
) -> bool {
    let Some(session) = session.filter(|s| !s.is_empty()) else {
        return record;
    };
    let Some(runtime) = env::var_os("XDG_RUNTIME_DIR").filter(|dir| !dir.is_empty()) else {
        return record;
    };
    let Ok(cwd) = env::current_dir() else {
        return record;
    };
    let path = fault_path(&runtime, provider, session, &cwd, kind);
    if !record {
        let _ = fs::remove_file(&path);
        if let Some(dir) = path.parent() {
            let _ = fs::remove_dir(dir);
        }
        return false;
    }
    let Some(dir) = path.parent() else {
        return true;
    };
    if fs::create_dir_all(dir).is_err() {
        return true;
    }
    let Ok(mut file) = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
    else {
        return true;
    };
    if file.lock().is_err() {
        return true;
    }
    let mut saved = String::new();
    if file.read_to_string(&mut saved).is_err() {
        return true;
    }
    if saved == message {
        return false;
    }
    if file.set_len(0).is_err()
        || file.rewind().is_err()
        || file.write_all(message.as_bytes()).is_err()
        || file.set_len(message.len() as u64).is_err()
    {
        return true;
    }
    true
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
