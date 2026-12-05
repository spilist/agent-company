use super::{
    Conversation, Entry, Event, Receipt, Result, Source,
    codex::{Snapshot, digest},
    generated,
};
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params};
use std::{
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    time::Duration,
};

pub fn import_codex(root: &Path, paths: &[PathBuf]) -> Result<Vec<Receipt>> {
    if paths.is_empty() {
        return Err("select at least one Codex log".into());
    }
    let snapshots: Vec<_> = paths
        .iter()
        .map(|path| Snapshot::read(path))
        .collect::<Result<_>>()?;
    create_directory(root)?;
    let archive = root.join("sources");
    create_directory(&archive)?;
    for snapshot in &snapshots {
        preserve(&archive, snapshot)?;
    }
    File::open(root)?.sync_all()?;
    let mut connection = Connection::open(root.join("conversations.sqlite3"))?;
    connection.busy_timeout(Duration::from_secs(5))?;
    connection.execute_batch("PRAGMA foreign_keys = ON; PRAGMA synchronous = FULL;")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let version: u32 = transaction.pragma_query_value(None, "user_version", |row| row.get(0))?;
    match version {
        0 => transaction.execute_batch(include_str!("schema.sql"))?,
        1 => (),
        _ => return Err(format!("unsupported conversation schema version {version}").into()),
    }
    let mut receipts = Vec::new();
    for snapshot in &snapshots {
        let previous: Option<(String, i64)> = transaction.query_row(
            "SELECT s.digest, s.consumed_bytes FROM source_heads h JOIN snapshots s ON s.digest = h.snapshot WHERE h.path = ?1",
            [&snapshot.path], |row| Ok((row.get(0)?, row.get(1)?)),
        ).optional()?;
        if let Some((hash, consumed)) = previous {
            let bytes = fs::read(archive.join(format!("{hash}.jsonl")))?;
            if digest(&bytes) != hash {
                return Err(format!(
                    "source snapshot {hash} is damaged; restore it before importing"
                )
                .into());
            }
            let previous_prefix = bytes
                .get(..usize::try_from(consumed)?)
                .ok_or("preserved source coverage exceeds its snapshot")?;
            if !generated::source_continues(previous_prefix, &snapshot.bytes[..snapshot.consumed]) {
                return Err(format!("{} no longer extends its committed prefix; inspect the changed source before retrying", snapshot.path).into());
            }
        }
        transaction.execute(
            "INSERT INTO snapshots (digest, original_path, session_id, source_bytes, consumed_bytes, records, selected_events)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) ON CONFLICT(digest) DO NOTHING",
            params![snapshot.digest, snapshot.path, snapshot.session, i64::try_from(snapshot.bytes.len())?, i64::try_from(snapshot.consumed)?, i64::try_from(snapshot.records)?, i64::try_from(snapshot.events.len())?],
        )?;
        let mut inserted = 0;
        let mut replayed = 0;
        for (line, event) in &snapshot.events {
            let encoded = serde_json::to_string(event)?;
            let previous: Option<(i64, String)> = transaction
                .query_row(
                    "SELECT sequence, event_json FROM events WHERE session_id = ?1 AND event_id = ?2",
                    params![snapshot.session, event.id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?;
            let action = generated::classify(
                previous.is_some(),
                previous
                    .as_ref()
                    .is_some_and(|(_, value)| value == &encoded),
            );
            let sequence = match action {
                generated::Disposition::Insert => {
                    transaction.execute(
                        "INSERT INTO events (session_id, event_id, timestamp, event_json) VALUES (?1, ?2, ?3, ?4)",
                        params![snapshot.session, event.id, event.timestamp, encoded],
                    )?;
                    inserted += 1;
                    transaction.last_insert_rowid()
                }
                generated::Disposition::Replay => {
                    replayed += 1;
                    previous.ok_or("replay requires an existing event")?.0
                }
                generated::Disposition::Conflict => {
                    return Err(format!(
                        "{}:{}: event {} in session {} conflicts with the preserved record; this import was rolled back",
                        snapshot.path, line, event.id, snapshot.session
                    ).into());
                }
            };
            transaction.execute(
                "INSERT INTO occurrences (snapshot, line, event_sequence) VALUES (?1, ?2, ?3) ON CONFLICT(snapshot, line) DO NOTHING",
                params![snapshot.digest, i64::try_from(*line)?, sequence],
            )?;
        }
        receipts.push(Receipt {
            session: snapshot.session.clone(),
            snapshot: snapshot.digest.clone(),
            source_bytes: snapshot.bytes.len(),
            consumed_bytes: snapshot.consumed,
            deferred_bytes: snapshot.bytes.len() - snapshot.consumed,
            selected_events: snapshot.events.len(),
            inserted,
            replayed,
        });
        transaction.execute(
            "INSERT INTO source_heads (path, snapshot) VALUES (?1, ?2) ON CONFLICT(path) DO UPDATE SET snapshot = excluded.snapshot",
            params![snapshot.path, snapshot.digest],
        )?;
    }
    transaction.commit().map_err(|error| {
        format!(
            "SQLite commit outcome is unknown ({error}); inspect the store or retry the same inputs"
        )
    })?;
    Ok(receipts)
}

fn create_directory(path: &Path) -> Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)?;
    Ok(())
}

fn preserve(directory: &Path, snapshot: &Snapshot) -> Result<()> {
    let destination = directory.join(format!("{}.jsonl", snapshot.digest));
    let mut temporary = tempfile::NamedTempFile::new_in(directory)?;
    temporary.write_all(&snapshot.bytes)?;
    temporary.as_file().sync_all()?;
    match temporary.persist_noclobber(&destination) {
        Ok(_) => (),
        Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => {
            if fs::read(&destination)? != snapshot.bytes {
                return Err(format!(
                    "source snapshot {} is damaged; restore it before importing",
                    snapshot.digest
                )
                .into());
            }
        }
        Err(error) => return Err(error.into()),
    }
    File::open(directory)?.sync_all()?;
    Ok(())
}

pub fn read(root: &Path, session: &str, around: Option<&str>) -> Result<Conversation> {
    let connection = Connection::open_with_flags(
        root.join("conversations.sqlite3"),
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;
    let version: u32 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version != 1 {
        return Err(format!("unsupported conversation schema version {version}").into());
    }
    let mut query = connection.prepare(
        "SELECT sequence, event_json FROM events WHERE session_id = ?1 ORDER BY timestamp, sequence",
    )?;
    let rows = query.query_map([session], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
    })?;
    let mut entries = Vec::new();
    for row in rows {
        let (sequence, encoded) = row?;
        let event: Event = serde_json::from_str(&encoded)?;
        let mut sources = connection.prepare(
            "SELECT snapshot, line FROM occurrences WHERE event_sequence = ?1 ORDER BY snapshot, line",
        )?;
        let sources = sources
            .query_map([sequence], |row| {
                Ok(Source {
                    snapshot: row.get(0)?,
                    line: row.get(1)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        entries.push(Entry { event, sources });
    }
    if entries.is_empty() {
        return Err(format!("no preserved conversation for session {session}").into());
    }
    let total_events = entries.len();
    let first_event = if let Some(id) = around {
        let index = entries
            .iter()
            .position(|entry| entry.event.id == id)
            .ok_or_else(|| format!("event {id} is not present in session {session}"))?;
        let first = index.saturating_sub(2);
        entries.truncate((index + 3).min(total_events));
        entries.drain(..first);
        first + 1
    } else {
        1
    };
    Ok(Conversation {
        session: session.into(),
        total_events,
        first_event,
        entries,
    })
}
