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

pub fn acting(
    root: &Path,
    headers: &axum::http::HeaderMap,
    actor: &str,
    acting: Option<&str>,
) -> Result<()> {
    let proof = headers.get("acting-authorization");
    let proof = match proof.and_then(|value| value.to_str().ok()) {
        Some(value) => authenticate(root, value)?,
        None => None,
    };
    let proved = acting.is_some() && proof.as_deref() == acting;
    match super::generated::acting_stands(actor == "administration", acting.is_some(), proved) {
        true => Ok(()),
        false => Err("A request by the administration key names its acting session and carries that session's own credential; no other request names one".into()),
    }
}

pub(super) fn path(root: &Path, session: Option<&str>) -> Result<PathBuf> {
    match session {
        None => Ok(root.join("commander.key")),
        Some("administration") => Ok(root.join("administration.key")),
        Some(session) => {
            journal::store::validate_key(session)?;
            if super::generated::reserved(session) {
                return Err("Reserved credential identity".into());
            }
            Ok(root.join("credentials").join(format!("{session}.key")))
        }
    }
}
pub(super) fn secret() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| "Cannot generate access credential")?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
/// Write a new owner-only secret file; one that appeared meanwhile is kept.
pub(super) fn create(path: &Path, value: &str) -> Result<()> {
    let parent = path.parent().ok_or("Credential directory is missing")?;
    let parent = if parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        parent
    };
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(value.as_bytes())?;
    file.as_file().sync_all()?;
    match file.persist_noclobber(path) {
        Ok(_) => Ok(fs::File::open(parent)?.sync_all()?),
        Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(e.into()),
    }
}
pub(super) fn valid(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}
pub fn key(root: &Path, session: Option<&str>) -> Result<String> {
    if let Some(session) = session.filter(|id| *id != "administration") {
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
        let secret = secret()?;
        create(
            &path,
            &session.map_or_else(|| secret.clone(), |id| format!("{id}:{secret}")),
        )?;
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
pub fn file(root: &Path, session: &str) -> Result<PathBuf> {
    key(root, Some(session))?;
    path(root, Some(session))
}
pub fn main_key(root: &Path) -> Result<Option<(String, PathBuf)>> {
    let db = rusqlite::Connection::open_with_flags(
        root.join("journal.sqlite3"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;
    let Some(session) = super::lifecycle::main_session(&db)? else {
        return Ok(None);
    };
    let path = path(root, Some(&session))?;
    let create = format!("ac workspace key {} {session}", root.display());
    let value = match fs::read_to_string(&path) {
        Ok(value) => value,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(format!(
                "The current main's credential {} does not exist; run `{create}`",
                path.display()
            )
            .into());
        }
        Err(error) => return Err(error.into()),
    };
    // `ac workspace key` keeps an existing file, so a bad one is moved aside first.
    let secret = value.strip_prefix(&format!("{session}:"));
    if !secret.is_some_and(valid) {
        return Err(format!(
            "The current main's credential {path} is not {session}'s key; move it aside, then run `{create}`",
            path = path.display()
        )
        .into());
    }
    Ok(Some((session, path)))
}
pub fn authenticate(root: &Path, token: &str) -> Result<Option<String>> {
    let (session, secret) = token
        .split_once(':')
        .map_or((None, token), |(id, key)| (Some(id), key));
    let Some(path) = valid(secret).then(|| path(root, session).ok()).flatten() else {
        return Ok(None);
    };
    let standing = session.is_none_or(|id| id == "administration");
    let expected = match fs::read_to_string(path) {
        Ok(expected) => expected,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && !standing && root.is_dir() => {
            return Ok(None);
        }
        Err(e) => return Err(e.into()),
    };
    let held = expected
        .split_once(':')
        .map_or((None, &*expected), |(id, key)| (Some(id), key));
    if !valid(held.1) {
        return Err("Invalid credential file; restore or rotate it explicitly".into());
    }
    let same = storage::digest(token.as_bytes()) == storage::digest(expected.as_bytes());
    Ok(same.then(|| session.unwrap_or("commander").into()))
}
