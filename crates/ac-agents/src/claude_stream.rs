//! Incrementally pin and index append-only transcript heads in a shared database.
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
const SESSION_LIMIT: i64 = 16;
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

mod schema;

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
    prepare(db)?;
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
            "SELECT path,stamp,session,tool,size,complete FROM capture WHERE session=?1",
            [session],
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
            tx.execute("UPDATE capture SET stamp=?1,tool=?2,size=?3,offset=0,hash=?4,carry=x'',complete=0,digest=NULL WHERE session=?5",params![wanted.1,wanted.3,wanted.4,hash.as_slice(),session])?;
        }
    } else {
        let count: i64 = tx.query_row("SELECT count(*) FROM capture", [], |r| r.get(0))?;
        if count >= SESSION_LIMIT {
            return Err("Pinned session capacity is full".into());
        }
        let hash = Sha256::new().serialize();
        tx.execute("INSERT INTO capture(session,path,stamp,tool,size,offset,hash,carry,complete,digest) VALUES(?3,?1,?2,?4,?5,0,?6,x'',0,NULL)",params![wanted.0,wanted.1,wanted.2,wanted.3,wanted.4,hash.as_slice()])?;
    }
    tx.commit()?;
    Ok(())
}

/// Apply the shared archive bounds and migrate any retained legacy head before reads or writes.
pub fn prepare(db: &mut Connection) -> Result<()> {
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
    schema::setup(db)?;
    Ok(())
}

/// Copies and indexes at most 512 KiB of the fixed prefix in one atomic transaction. The final
/// step also re-hashes that prefix (at most 256 MiB) during a quiet, metadata-stable read before
/// pinning it. Appends between steps are allowed; a rewrite, a change during the final read,
/// partial final line, oversized record or malformed JSON fails without advancing the cursor.
pub fn advance(db: &mut Connection, path: &Path) -> Result<(u64, u64, Option<String>)> {
    let path_key = path.canonicalize()?.to_string_lossy().into_owned();
    let tx = db.transaction()?;
    let session: String = tx
        .query_row(
            "SELECT session FROM capture WHERE path=?1",
            [&path_key],
            |r| r.get(0),
        )
        .optional()?
        .ok_or("Capture path is unknown")?;
    let (canonical, expected, size, offset, state, mut carry, done, digest): CaptureState = tx
        .query_row(
            "SELECT path,stamp,size,offset,hash,carry,complete,digest FROM capture WHERE session=?1",
            [&session],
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
    if path_key != canonical {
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
            "SELECT offset,bytes FROM chunks WHERE session=?1 AND offset=?2",
            params![&session, i64::try_from(offset)?],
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
        let total: i64 = tx.query_row(
            "SELECT COALESCE(sum(length(bytes)),0) FROM chunks",
            [],
            |r| r.get(0),
        )?;
        if total
            .checked_add(i64::try_from(bytes.len())?)
            .is_none_or(|n| n > LIMIT as i64)
        {
            return Err("Pinned source capacity is full".into());
        }
        tx.execute(
            "INSERT INTO chunks VALUES(?1,?2,?3)",
            params![&session, i64::try_from(offset)?, &bytes],
        )?;
    }
    if retained.is_none() {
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
                &session,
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
        pin_head(&tx, &session, digest, size)?;
    }
    tx.execute(
        "UPDATE capture SET offset=?1,hash=?2,carry=?3,complete=?4,digest=?5 WHERE session=?6",
        params![
            i64::try_from(next)?,
            hash.serialize().as_slice(),
            carry,
            complete,
            digest,
            &session
        ],
    )?;
    tx.commit()?;
    Ok((next, size, digest))
}

fn pin_head(db: &Connection, session: &str, digest: &str, size: u64) -> Result<()> {
    let exists: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM heads WHERE session=?1 AND digest=?2)",
        params![session, digest],
        |r| r.get(0),
    )?;
    let count: i64 = db.query_row("SELECT count(*) FROM heads", [], |r| r.get(0))?;
    if !exists && count >= HEAD_LIMIT {
        return Err("Pinned source capacity is full".into());
    }
    db.execute(
        "INSERT OR IGNORE INTO heads VALUES(?1,?2,?3)",
        params![session, digest, i64::try_from(size)?],
    )?;
    Ok(())
}

/// Discard only an incomplete attempt after a changed source or abandoned caller. Pinned
/// heads and their bytes remain. The next `start` rechecks the retained prefix from byte zero.
pub fn discard_incomplete(db: &mut Connection, session: &str) -> Result<()> {
    let tx = db.transaction()?;
    let complete: bool = tx.query_row(
        "SELECT complete FROM capture WHERE session=?1",
        [session],
        |r| r.get(0),
    )?;
    if complete {
        return Err("A completed capture cannot be discarded".into());
    }
    let head: Option<(String, i64)> = tx
        .query_row(
            "SELECT digest,size FROM heads WHERE session=?1 ORDER BY size DESC LIMIT 1",
            [session],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let size = head.as_ref().map_or(0, |(_, size)| *size);
    tx.execute(
        "DELETE FROM tools WHERE session=?1 AND row_id IN (SELECT id FROM rows WHERE session=?1 AND finish>?2)",
        params![session,size],
    )?;
    tx.execute(
        "DELETE FROM rows WHERE session=?1 AND finish>?2",
        params![session, size],
    )?;
    tx.execute(
        "DELETE FROM chunks WHERE session=?1 AND offset>=?2",
        params![session, size],
    )?;
    if let Some((digest, size)) = head {
        tx.execute(
            "UPDATE capture SET size=?1,offset=?1,complete=1,digest=?2,carry=x'' WHERE session=?3",
            params![size, digest, session],
        )?;
    } else {
        tx.execute("DELETE FROM capture WHERE session=?1", [session])?;
    }
    tx.commit()?;
    Ok(())
}

fn index(db: &Connection, session: &str, line: &[u8], finish: u64, count: &mut i64) -> Result<()> {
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
        "INSERT INTO rows VALUES(?1,?2,?3,?4)",
        params![session, id, line, i64::try_from(finish)?],
    )?;
    *count += 1;
    if let Some(blocks) = row["message"]["content"].as_array() {
        for block in blocks.iter().filter(|block| block["type"] == "tool_use") {
            let tool = block["id"]
                .as_str()
                .ok_or("Tool invocation has no identity")?;
            db.execute("INSERT INTO tools VALUES(?1,?2,?3,1) ON CONFLICT(session,id,row_id) DO UPDATE SET hits=hits+1", params![session,tool, id])?;
        }
    }
    Ok(())
}

mod resolve;
pub use resolve::{SourcePrefix, descendant_inputs, sources};

mod local;
pub use local::local_path;

#[cfg(test)]
mod tests;
mod verify;
