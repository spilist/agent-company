use super::{Receipt, Result, generated, snapshot::Snapshot, sources};
use crate::storage::{create_directory, database};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use std::{
    collections::HashMap,
    fs::File,
    path::{Path, PathBuf},
};

pub fn import(agent: &str, root: &Path, paths: &[PathBuf]) -> Result<Vec<Receipt>> {
    ingest(root, &read_snapshots(agent, paths)?)
}

fn read_snapshots(agent: &str, paths: &[PathBuf]) -> Result<Vec<Snapshot>> {
    paths
        .iter()
        .map(|path| Snapshot::read(agent, path))
        .collect()
}

fn ingest(root: &Path, snapshots: &[Snapshot]) -> Result<Vec<Receipt>> {
    create_directory(root)?;
    let archive = root.join("sources");
    create_directory(&archive)?;
    File::open(root)?.sync_all()?;
    let mut connection = database(&root.join("conversations.sqlite3"))?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    prepare(&transaction)?;
    let mut receipts = Vec::new();
    let mut created = sources::Created::default();
    for snapshot in snapshots {
        let mut inserted = 0;
        let mut replayed = 0;
        let mut lines = Vec::new();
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
            lines.push((sequence, i64::try_from(*line)?));
        }
        let placement = place(&transaction, &archive, snapshot, &lines, &mut created)?;
        transaction.execute(
            "INSERT INTO snapshots (digest, original_path, session_id, source_bytes, consumed_bytes, records, selected_events, agent)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8) ON CONFLICT(digest) DO UPDATE SET agent = excluded.agent WHERE agent IS NULL",
            params![snapshot.digest, snapshot.path, snapshot.session, i64::try_from(snapshot.bytes.len())?, i64::try_from(snapshot.consumed)?, i64::try_from(snapshot.records)?, i64::try_from(snapshot.events.len())?, snapshot.agent],
        )?;
        if placement.action != generated::StoreAction::Known
            || adds_only_here(&transaction, placement.container, snapshot, &lines)?
        {
            for (sequence, line) in &lines {
                transaction.execute(
                    "INSERT INTO event_lines (event_sequence, container, line, since) VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT DO UPDATE SET since = excluded.since WHERE excluded.since < since",
                    params![sequence, placement.container, line, i64::try_from(snapshot.records)?],
                )?;
            }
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
    created.keep();
    transaction.commit().map_err(|error| {
        format!(
            "SQLite commit outcome is unknown ({error}); inspect the store or retry the same inputs"
        )
    })?;
    let _ = reclaim(&connection);
    Ok(receipts)
}

fn prepare(db: &Connection) -> Result<()> {
    match db.pragma_query_value(None, "user_version", |row| row.get(0))? {
        0 => db.execute_batch(concat!(
            include_str!("schema.sql"),
            include_str!("containers.sql")
        ))?,
        2 => {
            db.execute_batch(concat!(
                "ALTER TABLE occurrences RENAME TO listed_occurrences;",
                include_str!("containers.sql"),
                "INSERT INTO event_lines (event_sequence, container, line, since)
                 SELECT o.event_sequence, l.container, o.line, s.records
                 FROM snapshots s
                 CROSS JOIN stored_snapshots l ON l.digest = s.digest
                 CROSS JOIN listed_occurrences o ON o.snapshot = s.digest
                 WHERE true
                 ON CONFLICT DO UPDATE SET since = excluded.since WHERE excluded.since < since;"
            ))?;
            let same = "SELECT NOT EXISTS (
                SELECT 1 FROM snapshots s
                LEFT JOIN stored_snapshots l ON l.digest = s.digest
                WHERE l.digest IS NULL
            ) AND NOT EXISTS (
                SELECT 1 FROM listed_occurrences o
                LEFT JOIN snapshots s ON s.digest = o.snapshot
                LEFT JOIN stored_snapshots l ON l.digest = o.snapshot
                WHERE s.digest IS NULL OR l.digest IS NULL
            ) AND (SELECT count(*) FROM occurrences) = (SELECT count(*) FROM listed_occurrences)";
            if !db.query_row(same, [], |row| row.get(0))? {
                return Err("The recorded snapshots do not follow from their containers; the conversation store is unchanged".into());
            }
            db.execute_batch("DROP TABLE listed_occurrences")?;
        }
        3 => (),
        version => return Err(format!("Unsupported conversation schema version {version}").into()),
    }
    Ok(())
}

fn reclaim(db: &Connection) -> rusqlite::Result<()> {
    let mostly_free =
        "SELECT freelist_count * 2 > page_count FROM pragma_freelist_count, pragma_page_count";
    if db.query_row(mostly_free, [], |row| row.get(0))? {
        db.execute_batch("VACUUM")?;
    }
    Ok(())
}

fn place(
    db: &Connection,
    archive: &Path,
    snapshot: &Snapshot,
    lines: &[(i64, i64)],
    created: &mut sources::Created,
) -> Result<sources::Placement> {
    let target = db
        .query_row(
            "SELECT l.container FROM source_heads h JOIN stored_snapshots l ON l.digest = h.snapshot WHERE h.path = ?1",
            [&snapshot.path],
            |row| row.get(0),
        )
        .optional()?
        .map(|id| Result::Ok((id, listings_hold(db, id, snapshot, lines)?)))
        .transpose()?;
    sources::store(
        db,
        archive,
        target,
        &snapshot.digest,
        &snapshot.bytes,
        created,
    )
}

fn listings_hold(
    db: &Connection,
    container: i64,
    snapshot: &Snapshot,
    lines: &[(i64, i64)],
) -> Result<bool> {
    let records = i64::try_from(snapshot.records)?;
    let mut listed = listed_since(db, container)?;
    let next = next_records(db, container, &snapshot.digest, records)?;
    let others_keep = lines.iter().all(|line| {
        let since = listed.remove(line);
        next.is_none_or(|next| since.is_some_and(|since| since <= next))
    });
    Ok(others_keep && listed.values().all(|since| *since > records))
}

fn adds_only_here(
    db: &Connection,
    container: i64,
    snapshot: &Snapshot,
    lines: &[(i64, i64)],
) -> Result<bool> {
    let same_adapter: bool = db.query_row(
        "SELECT agent = ?2 FROM snapshots WHERE digest = ?1",
        params![snapshot.digest, snapshot.agent],
        |row| row.get(0),
    )?;
    let records = i64::try_from(snapshot.records)?;
    let Some(next) = next_records(db, container, &snapshot.digest, records)? else {
        return Ok(same_adapter);
    };
    let listed = listed_since(db, container)?;
    Ok(same_adapter
        && lines
            .iter()
            .all(|line| listed.get(line).is_some_and(|since| *since <= next)))
}

fn next_records(
    db: &Connection,
    container: i64,
    digest: &str,
    records: i64,
) -> Result<Option<i64>> {
    Ok(db.query_row(
        "SELECT min(s.records) FROM stored_snapshots l JOIN snapshots s ON s.digest = l.digest
         WHERE l.container = ?1 AND s.records >= ?2 AND s.digest <> ?3",
        params![container, records, digest],
        |row| row.get(0),
    )?)
}

fn listed_since(db: &Connection, container: i64) -> Result<HashMap<(i64, i64), i64>> {
    Ok(db
        .prepare("SELECT event_sequence, line, since FROM event_lines WHERE container = ?1")?
        .query_map([container], |row| {
            Ok(((row.get(0)?, row.get(1)?), row.get(2)?))
        })?
        .collect::<rusqlite::Result<_>>()?)
}
