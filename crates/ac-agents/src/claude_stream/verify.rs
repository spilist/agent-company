use super::{LIMIT, STEP};
use crate::Result;
use rusqlite::{Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::Path,
};

/// Compare the staged digest with the fixed source prefix in one quiet read. The fixed source
/// limit bounds work and the buffer bounds memory; source changes during this pass are refused.
pub(super) fn verify_live_prefix(
    file: &mut File,
    path: &Path,
    expected: &str,
    size: u64,
    digest: &str,
) -> Result<()> {
    let before = file.metadata()?;
    if !super::identity_matches(expected, &before)
        || before.len() < size
        || !crate::same_file(&before, &fs::metadata(path)?)
    {
        return Err("Transcript changed before prefix verification".into());
    }
    file.seek(SeekFrom::Start(0))?;
    let mut remaining = size;
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    while remaining != 0 {
        let count = usize::try_from(remaining.min(buffer.len() as u64))?;
        file.read_exact(&mut buffer[..count])?;
        hash.update(&buffer[..count]);
        remaining -= count as u64;
    }
    let after = file.metadata()?;
    if !crate::same_file(&before, &after) || !crate::same_file(&after, &fs::metadata(path)?) {
        return Err("Transcript changed during prefix verification".into());
    }
    let actual = hash
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    if actual != digest {
        return Err("Transcript prefix was rewritten during capture".into());
    }
    Ok(())
}

// Index rows are external-boundary data: verify both the whole pinned bytes and the exact row
// against the capture before returning any ancestry. Reads use one bounded chunk at a time.
pub(super) fn verify_bytes(db: &Connection, session: &str, size: i64, digest: &str) -> Result<()> {
    if size < 0 || size as u64 > LIMIT {
        return Err("Invalid pinned source length".into());
    }
    let mut query = db.prepare(
        "SELECT offset,bytes FROM chunks WHERE session=?1 AND offset<?2 ORDER BY offset",
    )?;
    let mut rows = query.query(rusqlite::params![session, size])?;
    let mut cursor = 0i64;
    let mut hash = Sha256::new();
    while let Some(row) = rows.next()? {
        let offset: i64 = row.get(0)?;
        let bytes: Vec<u8> = row.get(1)?;
        if offset != cursor
            || bytes.is_empty()
            || bytes.len() > STEP
            || offset + bytes.len() as i64 > size
        {
            return Err("Pinned source bytes are damaged".into());
        }
        cursor += bytes.len() as i64;
        hash.update(&bytes);
    }
    let actual = hash
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    if cursor != size || actual != digest {
        return Err("Pinned source digest does not match".into());
    }
    Ok(())
}

pub(super) fn verify_row(db: &Connection, session: &str, finish: i64, row: &[u8]) -> Result<()> {
    let mut cursor = finish
        .checked_sub(i64::try_from(row.len())?)
        .ok_or("Invalid row boundary")?;
    let mut checked = 0usize;
    while checked < row.len() {
        let (offset, bytes): (i64, Vec<u8>) = db
            .query_row(
                "SELECT offset,bytes FROM chunks WHERE session=?1 AND offset<=?2 ORDER BY offset DESC LIMIT 1",
                rusqlite::params![session,cursor],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or("Missing source chunk")?;
        let start = usize::try_from(cursor - offset)?;
        if start >= bytes.len() {
            return Err("Invalid source chunk boundary".into());
        }
        let count = (bytes.len() - start).min(row.len() - checked);
        if bytes[start..start + count] != row[checked..checked + count] {
            return Err("Indexed transcript row is damaged".into());
        }
        cursor += count as i64;
        checked += count;
    }
    Ok(())
}
