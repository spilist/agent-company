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

pub(super) fn receipt() -> Option<tempfile::NamedTempFile> {
    let runtime = env::var_os("XDG_RUNTIME_DIR").filter(|dir| !dir.is_empty())?;
    let dir = PathBuf::from(runtime).join("agent-company/receipts");
    fs::create_dir_all(&dir).ok()?;
    for left in fs::read_dir(&dir).into_iter().flatten().flatten() {
        let age = left.metadata().and_then(|file| file.modified());
        if age.is_ok_and(|at| at.elapsed().is_ok_and(|age| age.as_secs() > 86_400)) {
            let _ = fs::remove_file(left.path());
        }
    }
    tempfile::NamedTempFile::new_in(dir).ok()
}

pub(super) type Place<'a> = (&'a str, &'a Path);

fn memory(
    (provider, checkout): Place,
    session: Option<&str>,
    kind: &str,
    create: bool,
) -> Option<(fs::File, String)> {
    let session = session.filter(|s| !s.is_empty())?;
    let runtime = env::var_os("XDG_RUNTIME_DIR").filter(|dir| !dir.is_empty())?;
    let path = fault_path(&runtime, provider, session, checkout, kind);
    if create {
        fs::create_dir_all(path.parent()?).ok()?;
    }
    let mut file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(create)
        .truncate(false)
        .open(&path)
        .ok()?;
    file.lock().ok()?;
    let mut old = String::new();
    file.read_to_string(&mut old).ok()?;
    Some((file, old))
}

fn replace(file: &mut fs::File, old: &str, text: &str) -> std::io::Result<()> {
    if old == text {
        return Ok(());
    }
    file.rewind()?;
    file.write_all(text.as_bytes())?;
    file.set_len(text.len() as u64)
}

pub(super) fn check(
    place: Place,
    session: Option<&str>,
    kind: &str,
    message: &str,
    tell: bool,
) -> Option<u64> {
    let details: Vec<String> = (!message.is_empty())
        .then(|| message.to_owned())
        .into_iter()
        .collect();
    let unsaved = (tell && !details.is_empty()).then_some(0);
    let Some((mut file, old)) = memory(place, session, kind, unsaved.is_some()) else {
        return unsaved;
    };
    let now = fault_memory::now();
    let (text, due) = fault_memory::observed(&old, "launch", kind, &details, false, tell, now);
    if replace(&mut file, &old, &text).is_err() {
        return unsaved;
    }
    due.first().map(|due| due.since)
}

pub(super) fn told(place: Place, session: Option<&str>, kind: &str, message: &str, since: u64) {
    if let Some((mut file, old)) = memory(place, session, kind, false) {
        let text = fault_memory::acknowledged(&old, "launch", kind, message, since);
        let _ = replace(&mut file, &old, &text);
    }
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
