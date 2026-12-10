//! Incrementally pin and index append-only heads of one Claude transcript in a shared database.
//!
//! A caller must authorize the capture before opening this database, scope access to it, and
//! retain pinned sources for their consumers. This module does not attest
//! a sender, establish workspace authority, or bind a tool invocation to a task.
use crate::Result;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;
use sha2::{
    Digest, Sha256,
    digest::common::hazmat::{SerializableState, SerializedState},
};
use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::Path,
};
use verify::verify_live_prefix;

const LIMIT: u64 = 256 * 1024 * 1024;
const STEP: usize = 512 * 1024;
const LINE_LIMIT: usize = 4 * 1024 * 1024;
const EVENT_LIMIT: usize = 262_144;
const OUTPUT_LIMIT: usize = 8 * 1024 * 1024;
const HEAD_LIMIT: i64 = 4096;
const DB_LIMIT: i64 = 768 * 1024 * 1024;
type CaptureState = (
    String,
    String,
    i64,
    i64,
    Vec<u8>,
    Vec<u8>,
    bool,
    Option<String>,
);

/// One shared database admits one session, at most 256 MiB of source bytes and 4096 pinned
/// heads. A different session or full capacity is refused; retained heads are never evicted.
const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS capture(id INTEGER PRIMARY KEY CHECK(id=1), path TEXT NOT NULL, stamp TEXT NOT NULL, session TEXT NOT NULL, tool TEXT NOT NULL, size INTEGER NOT NULL, offset INTEGER NOT NULL, hash BLOB NOT NULL, carry BLOB NOT NULL, complete INTEGER NOT NULL, digest TEXT); CREATE TABLE IF NOT EXISTS chunks(offset INTEGER PRIMARY KEY, bytes BLOB NOT NULL); CREATE TABLE IF NOT EXISTS rows(id TEXT PRIMARY KEY, body BLOB NOT NULL, finish INTEGER NOT NULL); CREATE TABLE IF NOT EXISTS tools(id TEXT NOT NULL, row_id TEXT NOT NULL, hits INTEGER NOT NULL, PRIMARY KEY(id,row_id)); CREATE TABLE IF NOT EXISTS heads(digest TEXT PRIMARY KEY, size INTEGER NOT NULL);";

#[cfg(unix)]
fn stamp(m: &fs::Metadata) -> Result<String> {
    use std::os::unix::fs::MetadataExt;
    Ok(format!(
        "{}:{}:{}:{}:{}:{}:{}",
        m.dev(),
        m.ino(),
        m.len(),
        m.mtime(),
        m.mtime_nsec(),
        m.ctime(),
        m.ctime_nsec()
    ))
}

#[cfg(unix)]
fn identity_matches(saved: &str, meta: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    let mut parts = saved.split(':');
    parts.next().and_then(|p| p.parse::<u64>().ok()) == Some(meta.dev())
        && parts.next().and_then(|p| p.parse::<u64>().ok()) == Some(meta.ino())
}

#[cfg(not(unix))]
fn identity_matches(saved: &str, meta: &fs::Metadata) -> bool {
    stamp(meta).is_ok_and(|current| current == saved)
}
#[cfg(not(unix))]
fn stamp(m: &fs::Metadata) -> Result<String> {
    Ok(format!("{}:{:?}", m.len(), m.modified()?))
}

/// Establish a source fence. Identical calls replay; the shared store refuses a different
/// session, shrink or full capacity. New heads verify all retained prefix bytes in bounded steps.
pub fn start(db: &mut Connection, path: &Path, session: &str, tool: &str) -> Result<()> {
    if session.is_empty() || tool.is_empty() {
        return Err("Session and tool identity are required".into());
    }
    let file = File::open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() > LIMIT {
        return Err("Transcript exceeds the capture limit or is not a file".into());
    }
    let canonical = path.canonicalize()?.to_string_lossy().into_owned();
    if !crate::same_file(&meta, &fs::metadata(path)?) {
        return Err("Transcript changed before capture".into());
    }
    // A shared rollback-journal database and a page limit bound the database and avoid an
    // indefinitely retained WAL. One step writes at most one source chunk and its index.
    let mode: String = db.query_row("PRAGMA journal_mode=DELETE", [], |r| r.get(0))?;
    if mode != "delete" && mode != "memory" {
        return Err("Capture requires rollback journal mode".into());
    }
    let page: i64 = db.query_row("PRAGMA page_size", [], |r| r.get(0))?;
    let pages = DB_LIMIT / page;
    let actual: i64 = db.query_row(&format!("PRAGMA max_page_count={pages}"), [], |r| r.get(0))?;
    if actual > pages {
        return Err("Capture database already exceeds its capacity".into());
    }
    db.execute_batch(SCHEMA)?;
    let tx = db.transaction()?;
    let wanted = (
        canonical,
        stamp(&meta)?,
        session.to_owned(),
        tool.to_owned(),
        i64::try_from(meta.len())?,
    );
    let existing: Option<(String, String, String, String, i64, bool)> = tx
        .query_row(
            "SELECT path,stamp,session,tool,size,complete FROM capture WHERE id=1",
            [],
            |r| {
                Ok((
                    r.get("path")?,
                    r.get("stamp")?,
                    r.get("session")?,
                    r.get("tool")?,
                    r.get("size")?,
                    r.get("complete")?,
                ))
            },
        )
        .optional()?;
    if let Some(existing) = existing {
        // A live source may append during a resumable capture. Continue the fixed original
        // prefix only for the same tool, session and inode; the final verification proves its
        // bytes before a head becomes visible.
        let resuming = !existing.5
            && existing.0 == wanted.0
            && existing.2 == wanted.2
            && existing.3 == wanted.3
            && wanted.4 >= existing.4
            && identity_matches(&existing.1, &meta);
        if (
            existing.0.as_str(),
            existing.1.as_str(),
            existing.2.as_str(),
            existing.3.as_str(),
            existing.4,
        ) != (
            wanted.0.as_str(),
            wanted.1.as_str(),
            wanted.2.as_str(),
            wanted.3.as_str(),
            wanted.4,
        ) && !resuming
        {
            if !existing.5
                || existing.0 != wanted.0
                || existing.2 != wanted.2
                || wanted.4 < existing.4
            {
                return Err("Capture identity or source changed".into());
            }
            let count: i64 = tx.query_row("SELECT count(*) FROM heads", [], |r| r.get(0))?;
            if count >= HEAD_LIMIT {
                return Err("Pinned source capacity is full".into());
            }
            let hash = Sha256::new().serialize();
            tx.execute("UPDATE capture SET stamp=?1,tool=?2,size=?3,offset=0,hash=?4,carry=x'',complete=0,digest=NULL WHERE id=1",params![wanted.1,wanted.3,wanted.4,hash.as_slice()])?;
        }
    } else {
        let hash = Sha256::new().serialize();
        tx.execute(
            "INSERT INTO capture VALUES(1,?1,?2,?3,?4,?5,0,?6,x'',0,NULL)",
            params![
                wanted.0,
                wanted.1,
                wanted.2,
                wanted.3,
                wanted.4,
                hash.as_slice()
            ],
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// Copies and indexes at most 512 KiB of the fixed prefix in one atomic transaction. The final
/// step also re-hashes that prefix (at most 256 MiB) during a quiet, metadata-stable read before
/// pinning it. Appends between steps are allowed; a rewrite, a change during the final read,
/// partial final line, oversized record or malformed JSON fails without advancing the cursor.
pub fn advance(db: &mut Connection, path: &Path) -> Result<(u64, u64, Option<String>)> {
    let tx = db.transaction()?;
    let (canonical, expected, size, offset, state, mut carry, done, digest): CaptureState = tx
        .query_row(
            "SELECT path,stamp,size,offset,hash,carry,complete,digest FROM capture WHERE id=1",
            [],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                ))
            },
        )?;
    if done {
        return Ok((u64::try_from(offset)?, u64::try_from(size)?, digest));
    }
    let offset = u64::try_from(offset)?;
    let size = u64::try_from(size)?;
    if offset > size || size > LIMIT {
        return Err("Invalid capture cursor".into());
    }
    if path.canonicalize()?.to_string_lossy() != canonical {
        return Err("Capture path changed".into());
    }
    let mut file = File::open(path)?;
    let before = file.metadata()?;
    if !identity_matches(&expected, &before)
        || before.len() < size
        || !crate::same_file(&before, &fs::metadata(path)?)
    {
        return Err("Transcript changed during capture".into());
    }
    file.seek(SeekFrom::Start(offset))?;
    let retained: Option<(i64, Vec<u8>)> = tx
        .query_row(
            "SELECT offset,bytes FROM chunks WHERE offset=?1",
            [i64::try_from(offset)?],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let count = retained.as_ref().map_or(
        usize::try_from((size - offset).min(STEP as u64))?,
        |(_, bytes)| bytes.len(),
    );
    if count as u64 > size - offset {
        return Err("Pinned transcript is longer than source".into());
    }
    let mut bytes = vec![0; count];
    file.read_exact(&mut bytes)?;
    let after = file.metadata()?;
    if !identity_matches(&expected, &after)
        || after.len() < size
        || !crate::same_file(&after, &fs::metadata(path)?)
    {
        return Err("Transcript changed during capture".into());
    }
    let serialized = SerializedState::<Sha256>::try_from(state.as_slice())
        .map_err(|_| "Invalid capture hash state")?;
    let mut hash = Sha256::deserialize(&serialized).map_err(|_| "Invalid capture hash state")?;
    hash.update(&bytes);
    if let Some((_, old)) = &retained {
        if old != &bytes {
            return Err("Transcript does not extend its pinned prefix".into());
        }
    } else if !bytes.is_empty() {
        tx.execute(
            "INSERT INTO chunks VALUES(?1,?2)",
            params![i64::try_from(offset)?, &bytes],
        )?;
    }
    if retained.is_some() {
        let next = offset + bytes.len() as u64;
        let complete = next == size;
        let digest = complete.then(|| {
            hash.clone()
                .finalize()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        });
        if let Some(digest) = &digest {
            verify_live_prefix(&mut file, path, &expected, size, digest)?;
        }
        if let Some(digest) = &digest {
            tx.execute(
                "INSERT OR IGNORE INTO heads VALUES(?1,?2)",
                params![digest, i64::try_from(size)?],
            )?;
        }
        tx.execute(
            "UPDATE capture SET offset=?1,hash=?2,complete=?3,digest=?4 WHERE id=1",
            params![
                i64::try_from(next)?,
                hash.serialize().as_slice(),
                complete,
                digest
            ],
        )?;
        tx.commit()?;
        return Ok((next, size, digest));
    }
    let line_start = offset
        .checked_sub(carry.len() as u64)
        .ok_or("Invalid capture carry")?;
    carry.extend_from_slice(&bytes);
    let mut consumed = 0;
    let mut count: i64 = tx.query_row("SELECT count(*) FROM rows", [], |r| r.get(0))?;
    while let Some(end) = carry[consumed..].iter().position(|b| *b == b'\n') {
        let end = consumed + end + 1;
        if end - consumed > LINE_LIMIT {
            return Err("Transcript record exceeds the capture limit".into());
        }
        index(
            &tx,
            &carry[consumed..end],
            line_start + end as u64,
            &mut count,
        )?;
        consumed = end;
    }
    carry.drain(..consumed);
    if carry.len() > LINE_LIMIT {
        return Err("Transcript record exceeds the capture limit".into());
    }
    let next = offset + bytes.len() as u64;
    let complete = next == size;
    if complete && !carry.is_empty() {
        return Err("Transcript has an incomplete final record".into());
    }
    let digest = complete.then(|| {
        hash.clone()
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    });
    if let Some(digest) = &digest {
        verify_live_prefix(&mut file, path, &expected, size, digest)?;
    }
    if let Some(digest) = &digest {
        tx.execute(
            "INSERT OR IGNORE INTO heads VALUES(?1,?2)",
            params![digest, i64::try_from(size)?],
        )?;
    }
    tx.execute(
        "UPDATE capture SET offset=?1,hash=?2,carry=?3,complete=?4,digest=?5 WHERE id=1",
        params![
            i64::try_from(next)?,
            hash.serialize().as_slice(),
            carry,
            complete,
            digest
        ],
    )?;
    tx.commit()?;
    Ok((next, size, digest))
}

/// Discard only an incomplete attempt after a changed source or abandoned caller. Pinned
/// heads and their bytes remain. The next `start` rechecks the retained prefix from byte zero.
pub fn discard_incomplete(db: &mut Connection) -> Result<()> {
    let tx = db.transaction()?;
    let complete: bool =
        tx.query_row("SELECT complete FROM capture WHERE id=1", [], |r| r.get(0))?;
    if complete {
        return Err("A completed capture cannot be discarded".into());
    }
    let head: Option<(String, i64)> = tx
        .query_row(
            "SELECT digest,size FROM heads ORDER BY size DESC LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let size = head.as_ref().map_or(0, |(_, size)| *size);
    tx.execute(
        "DELETE FROM tools WHERE row_id IN (SELECT id FROM rows WHERE finish>?1)",
        [size],
    )?;
    tx.execute("DELETE FROM rows WHERE finish>?1", [size])?;
    tx.execute("DELETE FROM chunks WHERE offset>=?1", [size])?;
    if let Some((digest, size)) = head {
        tx.execute(
            "UPDATE capture SET size=?1,offset=?1,complete=1,digest=?2,carry=x'' WHERE id=1",
            params![size, digest],
        )?;
    } else {
        tx.execute("DELETE FROM capture WHERE id=1", [])?;
    }
    tx.commit()?;
    Ok(())
}

fn index(db: &Connection, line: &[u8], finish: u64, count: &mut i64) -> Result<()> {
    let row: Value = serde_json::from_slice(line)?;
    let Some(id) = row["uuid"].as_str() else {
        if matches!(
            row["type"].as_str(),
            Some("user" | "assistant" | "attachment")
        ) {
            return Err("Transcript message has no identity".into());
        }
        return Ok(());
    };
    if *count >= EVENT_LIMIT as i64 {
        return Err("Transcript has too many events".into());
    }
    db.execute(
        "INSERT INTO rows VALUES(?1,?2,?3)",
        params![id, line, i64::try_from(finish)?],
    )?;
    *count += 1;
    if let Some(blocks) = row["message"]["content"].as_array() {
        for block in blocks.iter().filter(|block| block["type"] == "tool_use") {
            let tool = block["id"]
                .as_str()
                .ok_or("Tool invocation has no identity")?;
            db.execute("INSERT INTO tools VALUES(?1,?2,1) ON CONFLICT(id,row_id) DO UPDATE SET hits=hits+1", params![tool, id])?;
        }
    }
    Ok(())
}

mod resolve;
pub use resolve::{SourcePrefix, sources};

/// Resolve a local transcript for this exact session under the controller's configured
/// provider directory. Request-supplied values never select the trusted root.
pub fn local_path(session: &str, input: &Path) -> Result<std::path::PathBuf> {
    let configured = std::env::var_os("CLAUDE_CONFIG_DIR").filter(|value| !value.is_empty());
    let home = std::env::var_os("HOME");
    let projects = projects_root(
        home.as_deref().map(Path::new),
        configured.as_deref().map(Path::new),
    )?;
    local_path_under(&projects, session, input)
}

fn projects_root(home: Option<&Path>, configured: Option<&Path>) -> Result<std::path::PathBuf> {
    let root = match configured {
        Some(root) if root.is_absolute() => root.to_path_buf(),
        Some(_) => return Err("Provider configuration directory must be absolute".into()),
        None => home.ok_or("Home directory is unavailable")?.join(".claude"),
    };
    Ok(root.join("projects"))
}

fn local_path_under(projects: &Path, session: &str, input: &Path) -> Result<std::path::PathBuf> {
    if session.is_empty()
        || !session
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        return Err("Invalid provider session identity".into());
    }
    let projects = projects.canonicalize()?;
    let candidate = input.canonicalize()?;
    if !candidate.starts_with(projects)
        || candidate.file_name().and_then(|name| name.to_str())
            != Some(format!("{session}.jsonl").as_str())
    {
        return Err("Transcript is outside the registered provider session".into());
    }
    Ok(candidate)
}

#[cfg(test)]
mod tests;
mod verify;
