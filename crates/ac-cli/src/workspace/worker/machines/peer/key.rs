use super::super::super::Result;
use super::{ask, json, slots};
use crate::workspace::credentials;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

pub(super) fn key_path(store: &Path, name: &str) -> Result<PathBuf> {
    credentials::path(store, Some(name))
}

/// Keeps the worker's key where its prompt says, readable only by this user.
pub(super) fn keep(store: &Path, name: &str, value: &str) -> Result<()> {
    if !value.starts_with(&format!("{name}:")) {
        return Err("The controller returned a key for another session".into());
    }
    let path = key_path(store, name)?;
    let parent = path.parent().ok_or("Credential directory is missing")?;
    crate::storage::create_directory(parent)?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(value.as_bytes())?;
    file.as_file().sync_all()?;
    match file.persist_noclobber(&path) {
        Ok(_) => Ok(()),
        Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => {
            (fs::read_to_string(&path)? == value)
                .then_some(())
                .ok_or_else(|| "A different key is already kept for this worker".into())
        }
        Err(e) => Err(e.error.into()),
    }
}

/// Releases the slot only after the controller confirmed the finish.
pub(super) fn finish(store: &Path, command: &[&str], name: &str, token: &str) -> Result<()> {
    let reply = ask(command, &json!({"op":"finish","name":name,"gone":true}))?;
    if reply["act"] != "finished" {
        return Err(format!("The controller did not finish {name}: {reply}").into());
    }
    let key = key_path(store, name)?;
    if key.exists() {
        fs::remove_file(key)?;
    }
    if !token.is_empty() {
        slots::release(token, false)?;
    }
    Ok(())
}
