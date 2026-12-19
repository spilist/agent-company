use crate::conversations::import;
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct SourceState {
    pub agent: String,
    pub log: String,
    pub import: &'static str,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct FileStamp {
    pub len: u64,
    pub modified: SystemTime,
}

pub(super) struct ArchivedHead {
    pub session: String,
    pub digest: String,
    pub agent: Option<String>,
    pub source_bytes: u64,
    pub consumed_bytes: u64,
}

pub(super) struct Verified {
    pub path: PathBuf,
    pub canon: String,
    pub agent: String,
    pub stamp: FileStamp,
    pub digest: String,
}

fn source_stamp(path: &Path) -> Result<FileStamp, String> {
    let meta = fs::metadata(path).map_err(|e| format!("recorded source is unavailable ({e})"))?;
    if !meta.is_file() {
        return Err("recorded source is not a regular file".into());
    }
    let modified = meta
        .modified()
        .map_err(|e| format!("recorded source modification time is unavailable ({e})"))?;
    Ok(FileStamp {
        len: meta.len(),
        modified,
    })
}

fn archive_head(root: &Path, canon: &str) -> Result<Option<ArchivedHead>, String> {
    let db_path = root.join("conversations.sqlite3");
    if !db_path.exists() {
        return Ok(None);
    }
    let db = Connection::open_with_flags(&db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("archive could not be read ({e})"))?;
    db.busy_timeout(Duration::from_secs(5))
        .map_err(|e| e.to_string())?;
    let head = db
        .query_row(
            "SELECT s.session_id, s.digest, s.agent, s.source_bytes, s.consumed_bytes
             FROM source_heads h JOIN snapshots s ON s.digest = h.snapshot WHERE h.path = ?1",
            [canon],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, i64>(4)?,
                ))
            },
        )
        .optional()
        .map_err(|e| format!("archive source heads could not be read ({e})"))?;
    match head {
        None => Ok(None),
        Some((session, digest, agent, source_bytes, consumed_bytes)) => Ok(Some(ArchivedHead {
            session,
            digest,
            agent,
            source_bytes: u64::try_from(source_bytes).map_err(|e| e.to_string())?,
            consumed_bytes: u64::try_from(consumed_bytes).map_err(|e| e.to_string())?,
        })),
    }
}

pub(super) fn catch_up(
    root: &Path,
    agent: &str,
    log: &str,
    session: &str,
) -> (SourceState, Option<Verified>) {
    let log_path = PathBuf::from(log);
    let failed = |import: &'static str, error: String| SourceState {
        agent: agent.to_owned(),
        log: log.to_owned(),
        import,
        error: Some(error),
    };
    let before = match source_stamp(&log_path) {
        Ok(stamp) => stamp,
        Err(error) => return (failed("failed", error), None),
    };
    let receipts = match import(agent, root, std::slice::from_ref(&log_path)) {
        Ok(receipts) => receipts,
        Err(error) => return (failed("failed", error.to_string()), None),
    };
    let Some(receipt) = receipts.last() else {
        return (failed("failed", "import produced no receipt".into()), None);
    };
    let import_state = if receipt.stored == "known" {
        "current"
    } else {
        "imported"
    };
    let after = match source_stamp(&log_path) {
        Ok(stamp) => stamp,
        Err(error) => return (failed("failed", error), None),
    };
    if receipt.session != session {
        return (
            failed(
                import_state,
                "recorded source log holds a different session".into(),
            ),
            None,
        );
    }
    if before != after {
        return (
            failed("failed", "recorded source changed during import".into()),
            None,
        );
    }
    if receipt.deferred_bytes > 0 {
        return (
            failed(
                import_state,
                format!(
                    "recorded source has {} deferred bytes after its last complete record",
                    receipt.deferred_bytes
                ),
            ),
            None,
        );
    }
    let canon = match fs::canonicalize(&log_path) {
        Ok(path) => match path.to_str() {
            Some(path) => path.to_owned(),
            None => {
                return (
                    failed("failed", "recorded source path is not UTF-8".into()),
                    None,
                );
            }
        },
        Err(error) => {
            return (
                failed(
                    "failed",
                    format!("recorded source path could not be resolved ({error})"),
                ),
                None,
            );
        }
    };
    let head = match archive_head(root, &canon) {
        Ok(Some(head)) => head,
        Ok(None) => {
            return (
                failed(
                    "failed",
                    "archive has no source head for the recorded source".into(),
                ),
                None,
            );
        }
        Err(error) => return (failed("failed", error), None),
    };
    if head.session != session
        || head.digest != receipt.snapshot
        || head.agent.as_deref() != Some(agent)
        || head.source_bytes != after.len
        || head.consumed_bytes != after.len
    {
        return (
            failed(
                import_state,
                "archive source head did not match the imported complete snapshot".into(),
            ),
            None,
        );
    }
    (
        SourceState {
            agent: agent.to_owned(),
            log: log.to_owned(),
            import: import_state,
            error: None,
        },
        Some(Verified {
            path: log_path,
            canon,
            agent: agent.to_owned(),
            stamp: after,
            digest: receipt.snapshot.clone(),
        }),
    )
}

pub(super) fn still_current(root: &Path, session: &str, source: &Verified) -> Result<(), String> {
    let stamp = source_stamp(&source.path)?;
    if stamp != source.stamp {
        return Err(format!(
            "source {} changed during the read; freshness is unknown",
            source.path.display()
        ));
    }
    match archive_head(root, &source.canon)? {
        Some(head)
            if head.session == session
                && head.digest == source.digest
                && head.agent.as_deref() == Some(source.agent.as_str())
                && head.source_bytes == source.stamp.len
                && head.consumed_bytes == source.stamp.len =>
        {
            Ok(())
        }
        _ => Err(format!(
            "archive source head changed during the read for {}",
            source.path.display()
        )),
    }
}

#[cfg(test)]
mod tests;
