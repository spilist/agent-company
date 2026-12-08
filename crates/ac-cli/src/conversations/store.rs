use super::{
    Receipt, Result, SelectionReceipt,
    codex::Snapshot,
    generated,
    lineage::Selection,
    sources::{self, Incoming},
};
use crate::storage::{create_directory, database, transaction};
use rusqlite::{OptionalExtension, params};
use std::{
    collections::HashSet,
    fs::File,
    path::{Path, PathBuf},
};

pub fn import_codex(root: &Path, paths: &[PathBuf]) -> Result<Vec<Receipt>> {
    ingest(root, &read_snapshots(paths)?, None)
}

pub fn select_codex(
    root: &Path,
    expected: Option<&str>,
    paths: &[PathBuf],
) -> Result<SelectionReceipt> {
    let snapshots = read_snapshots(paths)?;
    let selection = Selection::resolve(&snapshots)?;
    let imports = ingest(root, &snapshots, Some((&selection, expected)))?;
    Ok(SelectionReceipt {
        session: selection.session,
        head: selection.head,
        imports,
    })
}

/// Preserves Claude Code transcripts; selecting among rewound branches is not yet supported.
pub fn import_claude(root: &Path, paths: &[PathBuf]) -> Result<Vec<Receipt>> {
    let snapshots = paths
        .iter()
        .map(|path| super::claude::read(path))
        .collect::<Result<Vec<_>>>()?;
    ingest(root, &snapshots, None)
}

fn read_snapshots(paths: &[PathBuf]) -> Result<Vec<Snapshot>> {
    if paths.is_empty() {
        return Err("select at least one Codex log".into());
    }
    paths.iter().map(|path| Snapshot::read(path)).collect()
}

fn ingest(
    root: &Path,
    snapshots: &[Snapshot],
    selection: Option<(&Selection, Option<&str>)>,
) -> Result<Vec<Receipt>> {
    create_directory(root)?;
    let archive = root.join("sources");
    create_directory(&archive)?;
    File::open(root)?.sync_all()?;
    let mut connection = database(&root.join("conversations.sqlite3"))?;
    let transaction = transaction(
        &mut connection,
        "conversation",
        &[include_str!("schema.sql"), include_str!("selection.sql")],
    )?;
    transaction.execute_batch(include_str!("occurrence_lookup.sql"))?;
    transaction.execute_batch(sources::SCHEMA)?;
    if !super::reader::exact_index(&transaction)? {
        return Err("Conversation occurrence index has an unexpected definition".into());
    }
    let action = if let Some((selected, expected)) = selection {
        let current: Option<String> = transaction
            .query_row(
                "SELECT snapshot FROM conversation_heads WHERE session_id = ?1",
                [&selected.session],
                |row| row.get(0),
            )
            .optional()?;
        let action = generated::classify_head(
            current.as_deref() == Some(&selected.head),
            current.as_deref() == expected,
        );
        if action == generated::HeadAction::Conflict {
            return Err(format!("conversation head changed; expected {}, found {}; inspect it before selecting again", expected.unwrap_or("none"), current.as_deref().unwrap_or("none")).into());
        }
        Some(action)
    } else {
        None
    };
    let mut receipts = Vec::new();
    let mut created = sources::Created::default();
    for snapshot in snapshots {
        let placement = place(&transaction, &archive, snapshot, &mut created)?;
        transaction.execute(
            "INSERT INTO snapshots (digest, original_path, session_id, source_bytes, consumed_bytes, records, selected_events)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) ON CONFLICT(digest) DO NOTHING",
            params![snapshot.digest, snapshot.path, snapshot.session, i64::try_from(snapshot.bytes.len())?, i64::try_from(snapshot.consumed)?, i64::try_from(snapshot.records.len())?, i64::try_from(snapshot.events.len())?],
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
            stored: sources::action_name(placement.action),
            container: placement.container,
            added_bytes: placement.added,
            apart_from: placement.apart_from,
        });
        transaction.execute(
            "INSERT INTO source_heads (path, snapshot) VALUES (?1, ?2) ON CONFLICT(path) DO UPDATE SET snapshot = excluded.snapshot",
            params![snapshot.path, snapshot.digest],
        )?;
    }
    if action == Some(generated::HeadAction::Select)
        && let Some((selected, _)) = selection
    {
        transaction.execute(
            "INSERT INTO conversation_heads (session_id, snapshot) VALUES (?1, ?2)
             ON CONFLICT(session_id) DO UPDATE SET snapshot = excluded.snapshot",
            params![selected.session, selected.head],
        )?;
        transaction.execute(
            "DELETE FROM conversation_selection WHERE session_id = ?1",
            [&selected.session],
        )?;
        let mut seen = HashSet::new();
        for (snapshot, line) in &selected.occurrences {
            let sequence: i64 = transaction.query_row(
                "SELECT event_sequence FROM occurrences WHERE snapshot = ?1 AND line = ?2",
                params![snapshot, i64::try_from(*line)?],
                |row| row.get(0),
            )?;
            if seen.insert(sequence) {
                transaction.execute(
                    "INSERT INTO conversation_selection (session_id, position, event_sequence) VALUES (?1, ?2, ?3)",
                    params![selected.session, i64::try_from(seen.len())?, sequence],
                )?;
            }
        }
    }
    created.keep();
    transaction.commit().map_err(|error| {
        format!(
            "SQLite commit outcome is unknown ({error}); inspect the store or retry the same inputs"
        )
    })?;
    Ok(receipts)
}

/// Stores a snapshot in the container of its source's latest import, after that source's originals.
fn place(
    db: &rusqlite::Connection,
    archive: &Path,
    snapshot: &Snapshot,
    created: &mut sources::Created,
) -> Result<sources::Placement> {
    let container = |head: &str| {
        db.query_row(
            "SELECT container FROM stored_snapshots WHERE digest = ?1",
            [head],
            |row| row.get::<_, i64>(0),
        )
        .optional()
    };
    let head: Option<(String, String)> = db
        .query_row(
            "SELECT s.digest, s.original_path FROM source_heads h JOIN snapshots s ON s.digest = h.snapshot WHERE h.path = ?1",
            [&snapshot.path],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let target = match &head {
        Some((head, source)) => {
            if container(head)?.is_none() {
                sources::adopt(db, archive, source, created).map_err(|error| {
                    format!(
                        "{}: earlier snapshot {head} is not in a container and its original file cannot be used ({error}); restore it before importing",
                        snapshot.path
                    )
                })?;
            }
            container(head)?
        }
        None => None,
    };
    sources::store(
        db,
        archive,
        target,
        &snapshot.digest,
        &Incoming::Bytes(&snapshot.bytes),
        created,
    )
}
