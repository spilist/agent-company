use super::Result;
use crate::{journal, storage};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

pub fn bearer(headers: &axum::http::HeaderMap) -> Option<&str> {
    headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
}

fn path(root: &Path, session: Option<&str>) -> Result<PathBuf> {
    match session {
        None => Ok(root.join("commander.key")),
        Some(session) => {
            journal::store::validate_key(session)?;
            if ["commander", "controller"].contains(&session) {
                return Err("Reserved credential identity".into());
            }
            Ok(root.join("credentials").join(format!("{session}.key")))
        }
    }
}
fn valid(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}
pub fn key(root: &Path, session: Option<&str>) -> Result<String> {
    if let Some(session) = session {
        let db = rusqlite::Connection::open_with_flags(
            root.join("journal.sqlite3"),
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )?;
        super::store::load_session(&db, session)?;
    }
    let path = path(root, session)?;
    let parent = path.parent().ok_or("Credential directory is missing")?;
    storage::create_directory(parent)?;
    if !path.exists() {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).map_err(|_| "Cannot generate access credential")?;
        let secret: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        let value = session.map_or_else(|| secret.clone(), |id| format!("{id}:{secret}"));
        let mut file = tempfile::NamedTempFile::new_in(parent)?;
        file.write_all(value.as_bytes())?;
        file.as_file().sync_all()?;
        match file.persist_noclobber(&path) {
            Ok(_) => fs::File::open(parent)?.sync_all()?,
            Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => (),
            Err(e) => return Err(e.into()),
        }
    }
    let value = fs::read_to_string(path)?;
    let secret = match session {
        Some(id) => value
            .strip_prefix(&format!("{id}:"))
            .ok_or("Credential identity mismatch")?,
        None => &value,
    };
    if !valid(secret) {
        return Err("Invalid credential file; restore or rotate it explicitly".into());
    }
    Ok(value)
}
pub fn authenticate(root: &Path, token: &str) -> Option<String> {
    let (session, secret) = token
        .split_once(':')
        .map_or((None, token), |(id, key)| (Some(id), key));
    if !valid(secret) {
        return None;
    }
    let expected = fs::read_to_string(path(root, session).ok()?).ok()?;
    if storage::digest(token.as_bytes()) != storage::digest(expected.as_bytes()) {
        return None;
    }
    Some(session.unwrap_or("commander").into())
}

pub fn matches_digest(root: &Path, actor: &str, digest: &str) -> bool {
    let session = (actor != "commander").then_some(actor);
    path(root, session)
        .ok()
        .and_then(|p| fs::read(p).ok())
        .is_some_and(|bytes| storage::digest(&bytes) == digest)
}
