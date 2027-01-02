use super::Result;
use crate::{journal, storage};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

pub fn path(root: &Path, session: Option<&str>) -> Result<PathBuf> {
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
pub fn secret() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| "Cannot generate access credential")?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
pub fn request_key(variable: &str, prefix: &str, named: &str) -> Result<String> {
    let key = match std::env::var(variable) {
        Ok(key) => key,
        Err(std::env::VarError::NotPresent) => {
            let mut bytes = [0u8; 16];
            getrandom::fill(&mut bytes).map_err(|_| format!("Cannot generate {named} identity"))?;
            let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
            format!("{prefix}-{hex}")
        }
        Err(error) => return Err(error.into()),
    };
    journal::store::validate_key(&key)?;
    Ok(key)
}
/// Write a new owner-only secret file; one that appeared meanwhile is kept.
pub fn create(path: &Path, value: &str) -> Result<()> {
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
pub fn valid(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}
pub fn key(root: &Path, session: Option<&str>) -> Result<String> {
    if let Some(session) = session.filter(|id| *id != "administration") {
        let db = rusqlite::Connection::open_with_flags(
            root.join("journal.sqlite3"),
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )?;
        super::session_list::load_session(&db, session)?;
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
pub fn officer_key(root: &Path) -> Result<Option<(String, PathBuf)>> {
    if let Some(main) = main_key(root)? {
        return Ok(Some(main));
    }
    let db = rusqlite::Connection::open_with_flags(
        root.join("journal.sqlite3"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;
    let Some(stand_in) = super::lifecycle::stand_in_session(&db)? else {
        return Ok(None);
    };
    let session = stand_in.session;
    let path = path(root, Some(&session))?;
    let create = format!("ac workspace key {} {session}", root.display());
    let value = match fs::read_to_string(&path) {
        Ok(value) => value,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(format!(
                "The current officer's credential {} does not exist; run `{create}`",
                path.display()
            )
            .into());
        }
        Err(error) => return Err(error.into()),
    };
    let secret = value.strip_prefix(&format!("{session}:"));
    if !secret.is_some_and(valid) {
        return Err(format!(
            "The current officer's credential {path} is not {session}'s key; move it aside, then run `{create}`",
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
