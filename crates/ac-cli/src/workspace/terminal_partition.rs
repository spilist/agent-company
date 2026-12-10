//! Dispositions of unverified hook observations, never an attribution or causal link.
use super::{
    Result, generated,
    partition::{Span, destination, validate_spans},
    types::*,
};
use crate::storage;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

pub fn execute(db: &Connection, request: &Request, at: &str) -> Result<Value> {
    let Command::TerminalPartition {
        session,
        input,
        digest,
        previous,
        spans,
    } = &request.command
    else {
        return Err("A terminal partition operation is required".into());
    };
    let main = super::lifecycle::main_session(db)?.ok_or("No main session is bound")?;
    if super::store::load_session(db, &main)?.provider_session != *session {
        return Err("The main provider session changed".into());
    }
    let input = i64::try_from(*input)?;
    if input <= 0 {
        return Err("Invalid captured input identity".into());
    }
    let capture = crate::conversations::input_db()?;
    let body: Option<String> = capture.query_row("SELECT CASE WHEN length(CAST(text AS BLOB))<=65536 THEN text END FROM input_event WHERE session=?1 AND id=?2",params![session,input], |r| r.get(0)).optional()?.flatten();
    let body = body.ok_or("Captured input is unavailable or exceeds 65536 bytes")?;
    record(
        db, request, at, session, input, &body, digest, previous, spans,
    )
}

#[allow(clippy::too_many_arguments)]
fn record(
    db: &Connection,
    request: &Request,
    at: &str,
    session: &str,
    input: i64,
    body: &str,
    digest: &str,
    previous: &Option<String>,
    spans: &[Span],
) -> Result<Value> {
    let latest: Option<String> = db.query_row("SELECT id FROM workspace_terminal_partitions WHERE session=?1 AND input=?2 ORDER BY sequence DESC LIMIT 1", params![session,input], |r| r.get(0)).optional()?;
    if !generated::partition_basis(
        storage::digest(body.as_bytes()) == digest,
        &latest == previous,
        true,
    ) {
        return Err("Captured input or prior interpretation changed".into());
    }
    let count: i64 = db.query_row(
        "SELECT count(*) FROM workspace_terminal_partitions",
        [],
        |r| r.get(0),
    )?;
    if count >= 4096 {
        return Err("Terminal interpretation capacity reached".into());
    }
    let (encoded, versions) = validate_spans(db, spans, body, None, None)?;
    db.execute("INSERT INTO workspace_terminal_partitions(id,session,input,source_digest,source_text,previous,recorded_at,spans,versions) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",params![request.key,session,input,digest,body,previous,at,encoded,versions])?;
    Ok(json!({"partition":request.key,"state":"unverified","session":session,"input":input}))
}

/// Return the last interpretation, marking it historical on any changed source or destination.
pub(super) fn latest(
    db: &Connection,
    session: &str,
    input: i64,
    body: &str,
) -> Result<Option<Value>> {
    let row: Option<(String,String,String,String,String)> = db.query_row("SELECT id,source_digest,source_text,spans,versions FROM workspace_terminal_partitions WHERE session=?1 AND input=?2 ORDER BY sequence DESC LIMIT 1",params![session,input], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?))).optional()?;
    let Some((id, digest, original, spans, versions)) = row else {
        return Ok(None);
    };
    let spans: Vec<Span> = serde_json::from_str(&spans)?;
    let versions: Vec<String> = serde_json::from_str(&versions)?;
    let now = spans
        .iter()
        .map(|s| destination(db, None, None, s))
        .collect::<Result<Vec<_>>>()?;
    let current = storage::digest(body.as_bytes()) == digest
        && versions.len() == now.len()
        && now
            .iter()
            .zip(versions.iter())
            .all(|(a, b)| a.as_ref() == Some(b));
    Ok(Some(
        json!({"id":id,"digest":digest,"current":current,"source_text":original,"spans":spans}),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unverified_input_interpretation_fences_source_prior_and_destination() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE tasks(id TEXT PRIMARY KEY,document TEXT NOT NULL); CREATE TABLE workspace_interpretations(thread TEXT,document TEXT); CREATE TABLE workspace_comments(id TEXT PRIMARY KEY,thread TEXT,actor TEXT,body TEXT,digest TEXT); CREATE TABLE workspace_amendments(sequence INTEGER PRIMARY KEY,comment TEXT,digest TEXT); CREATE TABLE workspace_promises(id TEXT,source TEXT,source_digest TEXT); INSERT INTO tasks VALUES('task', '{\"revisions\":[{\"title\":\"First\"}]}');").unwrap();
        db.execute_batch(include_str!("terminal_partition.sql"))
            .unwrap();
        let source = "한 문장과 다른 요청";
        let digest = storage::digest(source.as_bytes());
        let request: Request = serde_json::from_value(json!({"key":"p1","actor":"commander","command":{"operation":"terminal_partition","session":"s","input":1,"digest":digest,"previous":null,"spans":[]}})).unwrap();
        let spans: Vec<Span> = serde_json::from_value(
            json!([{"start":0,"end":source.len(),"kind":"work","reference":"task","reason":null}]),
        )
        .unwrap();
        assert!(record(&db, &request, "t", "s", 1, source, &digest, &None, &spans).is_ok());
        assert_eq!(
            latest(&db, "s", 1, source).unwrap().unwrap()["current"],
            true
        );
        assert!(record(&db, &request, "t", "s", 1, source, &digest, &None, &spans).is_err());
        assert!(
            record(
                &db,
                &request,
                "t",
                "s",
                1,
                "changed",
                &digest,
                &Some("p1".into()),
                &spans
            )
            .is_err()
        );
        db.execute(
            "UPDATE tasks SET document='{\"revisions\":[{\"title\":\"Changed\"}]}' WHERE id='task'",
            [],
        )
        .unwrap();
        assert_eq!(
            latest(&db, "s", 1, source).unwrap().unwrap()["current"],
            false
        );
        assert_eq!(
            latest(&db, "s", 1, "changed").unwrap().unwrap()["current"],
            false
        );
        let mut gap = spans.clone();
        gap[0].start = 1;
        assert!(
            record(
                &db,
                &request,
                "t",
                "s",
                1,
                source,
                &digest,
                &Some("p1".into()),
                &gap
            )
            .is_err()
        );
        assert_eq!(
            db.query_row(
                "SELECT source_text FROM workspace_terminal_partitions",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            source
        );
    }
}
