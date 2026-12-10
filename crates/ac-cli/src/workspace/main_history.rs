//! Bound scans of recorded main bindings; no inferred session membership.
use super::Result;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;

pub(super) struct Binding {
    pub sequence: i64,
    pub provider: String,
}

/// Current main is available without scanning the journal. A zero sequence is a live cursor.
pub(super) fn current(db: &Connection) -> Result<Option<Binding>> {
    let Some(main) = super::lifecycle::main_session(db)? else {
        return Ok(None);
    };
    let provider = super::store::load_session(db, &main)?.provider_session;
    Ok(Some(Binding {
        sequence: 0,
        provider,
    }))
}

pub(super) fn history_start(db: &Connection) -> Result<i64> {
    let last: i64 = db.query_row(
        "SELECT COALESCE(MAX(sequence),0) FROM workspace_requests",
        [],
        |r| r.get(0),
    )?;
    Ok(last.checked_add(1).ok_or("Main history cursor overflow")?)
}

pub(super) fn select(
    db: &Connection,
    continuing: bool,
    binding: Option<i64>,
    before: Option<i64>,
) -> Result<(Option<Binding>, Option<i64>)> {
    if continuing {
        Ok((
            exact(db, binding.ok_or("Missing recorded main binding")?)?,
            None,
        ))
    } else if let Some(before) = before {
        scan(db, before)
    } else if let Some(current) = current(db)? {
        Ok((Some(current), None))
    } else {
        scan(db, i64::MAX)
    }
}

/// One bounded scan. `next` permits callers to advance over unrelated requests.
pub(super) fn scan(db: &Connection, before: i64) -> Result<(Option<Binding>, Option<i64>)> {
    let mut stmt = db.prepare("SELECT sequence,request FROM workspace_requests WHERE sequence<?1 ORDER BY sequence DESC LIMIT 100")?;
    let rows = stmt
        .query_map([before], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let continuation = if rows.len() == 100 {
        rows.last().map(|r| r.0)
    } else {
        None
    };
    for (sequence, encoded) in rows {
        let request: Value = serde_json::from_str(&encoded)?;
        if request["command"]["operation"] != "bind" {
            continue;
        }
        let (Some(commission), Some(session)) = (
            request["command"]["commission"].as_str(),
            request["command"]["session"].as_str(),
        ) else {
            continue;
        };
        let provider: Option<String> = db.query_row("SELECT json_extract(s.document,'$.provider_session') FROM workspace_commissions c JOIN workspace_sessions s ON s.id=?2 WHERE c.id=?1 AND c.role='main'",params![commission,session], |r| r.get(0)).optional()?;
        if let Some(provider) = provider {
            return Ok((Some(Binding { sequence, provider }), continuation));
        }
    }
    Ok((None, continuation))
}

pub(super) fn exact(db: &Connection, sequence: i64) -> Result<Option<Binding>> {
    if sequence == 0 {
        return current(db);
    }
    let before = sequence.checked_add(1).ok_or("Invalid binding cursor")?;
    Ok(scan(db, before)?
        .0
        .filter(|binding| binding.sequence == sequence))
}

pub(super) fn includes(db: &Connection, provider: &str) -> Result<bool> {
    Ok(db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_requests r JOIN workspace_commissions c ON c.id=json_extract(r.request,'$.command.commission') AND c.role='main' JOIN workspace_sessions s ON s.id=json_extract(r.request,'$.command.session') WHERE json_extract(r.request,'$.command.operation')='bind' AND json_extract(s.document,'$.provider_session')=?1)", [provider], |r| r.get(0))?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn discovers_only_actual_main_bindings_across_bounded_pages() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE workspace_requests(sequence INTEGER PRIMARY KEY,request TEXT); CREATE TABLE workspace_commissions(id TEXT PRIMARY KEY,role TEXT); CREATE TABLE workspace_sessions(id TEXT PRIMARY KEY,document TEXT); INSERT INTO workspace_commissions VALUES('main','main'),('other','other'); INSERT INTO workspace_sessions VALUES('a','{\"provider_session\":\"provider-a\"}'),('b','{\"provider_session\":\"provider-b\"}'); INSERT INTO workspace_requests VALUES(1,'{\"command\":{\"operation\":\"bind\",\"commission\":\"main\",\"session\":\"a\"}}'),(2,'{\"command\":{\"operation\":\"bind\",\"commission\":\"other\",\"session\":\"b\"}}');").unwrap();
        for seq in 3..=103 {
            db.execute("INSERT INTO workspace_requests VALUES(?1,'{\"command\":{\"operation\":\"comment\"}}')",[seq]).unwrap();
        }
        let (found, cursor) = scan(&db, i64::MAX).unwrap();
        assert!(found.is_none());
        let (found, _) = scan(&db, cursor.unwrap()).unwrap();
        assert_eq!(found.unwrap().provider, "provider-a");
        assert!(includes(&db, "provider-a").unwrap());
        assert!(!includes(&db, "provider-b").unwrap());
        assert!(exact(&db, 2).unwrap().is_none());
        assert_eq!(exact(&db, 1).unwrap().unwrap().provider, "provider-a");
    }
}
