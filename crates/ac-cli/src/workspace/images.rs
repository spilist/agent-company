use super::{Result, types::Command};
use crate::{journal, storage};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::path::Path;

pub const LIMIT: usize = 8 * 1024 * 1024;

pub(super) fn mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else {
        None
    }
}

pub(super) fn validate(bytes: &[u8]) -> Result<&'static str> {
    if bytes.is_empty() || bytes.len() > LIMIT {
        return Err("An image must contain at most 8 MiB".into());
    }
    mime(bytes).ok_or_else(|| "Use a PNG, JPEG, GIF or WebP image".into())
}

pub fn upload(root: &Path, actor: &str, bytes: &[u8]) -> Result<Value> {
    let mime = validate(bytes)?;
    let id = storage::digest(bytes);
    let mut db = storage::database(&root.join("journal.sqlite3"))?;
    let tx = journal::store::begin(&mut db)?;
    tx.execute("INSERT INTO workspace_images(id,mime,bytes,actor,recorded_at) VALUES(?1,?2,?3,?4,strftime('%Y-%m-%dT%H:%M:%fZ','now')) ON CONFLICT(id) DO NOTHING",params![id,mime,bytes,actor])?;
    tx.commit()?;
    Ok(json!({"id":id,"mime":mime,"size":bytes.len()}))
}

pub fn read(root: &Path, id: &str) -> Result<(String, Vec<u8>)> {
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    let (mime, bytes): (String, Vec<u8>) = db.query_row(
        "SELECT mime,bytes FROM workspace_images WHERE id=?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    if storage::digest(&bytes) != id {
        return Err("Preserved image does not match its digest".into());
    }
    Ok((mime, bytes))
}

pub(super) fn message_content(
    db: &Connection,
    command: &Command,
    ids: &[String],
) -> Result<Vec<Value>> {
    let mut images = content(db, ids)?;
    let releases = match command {
        Command::Discuss { image_releases, .. }
        | Command::Comment { image_releases, .. }
        | Command::Answer { image_releases, .. } => image_releases.as_deref(),
        _ => None,
    };
    if let Some(releases) = releases {
        if releases.len() != images.len() {
            return Err("Provide one client release or null per image".into());
        }
        for (image, release) in images.iter_mut().zip(releases) {
            if let Some(release) = release {
                if release.len() != 40 || !release.bytes().all(|c| c.is_ascii_hexdigit()) {
                    return Err("The client release must be a full Git revision".into());
                }
                image["client_release"] = json!(release);
            }
        }
    }
    Ok(images)
}

pub fn content(db: &Connection, ids: &[String]) -> Result<Vec<Value>> {
    if ids.len() > 8 {
        return Err("A message accepts at most eight images".into());
    }
    ids.iter()
        .map(|id| {
            let (mime, size): (String, i64) = db.query_row(
                "SELECT mime,length(bytes) FROM workspace_images WHERE id=?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            Ok(json!({"type":"image","id":id,"mime":mime,"size":size}))
        })
        .collect()
}

pub fn from_source(source: &str) -> Result<Vec<Value>> {
    let event: crate::conversations::Event = serde_json::from_str(source)?;
    Ok(from_content(event.content))
}

pub(super) fn from_content(content: Vec<Value>) -> Vec<Value> {
    content
        .into_iter()
        .filter(|c| c["type"] == "image")
        .collect()
}
