use super::{
    Message, Observation, Receiver, Refusal, Result, generated, journal, overlord, storage,
};
use rusqlite::{Connection, OptionalExtension, params};
use std::{collections::HashMap, path::Path};

pub fn recorded(root: &Path, named: &[String]) -> Result<Option<HashMap<String, Option<String>>>> {
    let path = root.join("journal.sqlite3");
    if !path.is_file() {
        return Ok(None);
    }
    let db = storage::read_database(&path)?;
    if !db.table_exists(None, "workspace_deliveries")? {
        return Ok(None);
    }
    let mut owner = db.prepare(
        "SELECT json_extract(document,'$.provider_session') FROM workspace_deliveries WHERE id=?1",
    )?;
    let mut found = HashMap::new();
    for id in named {
        if let Some(session) = owner.query_row([id], |r| r.get(0)).optional()? {
            found.insert(id.clone(), session);
        }
    }
    Ok(Some(found))
}

pub fn given(
    db: &Connection,
    delivery: &str,
    (session, thread): (&str, &str),
) -> Result<Vec<(String, i64)>> {
    let messages = "SELECT m.value->>'$.id',coalesce((SELECT sequence FROM workspace_amendments
             WHERE comment=m.value->>'$.id' AND digest=m.value->>'$.digest'),0)
         FROM workspace_deliveries d, json_each(d.document,'$.messages') m
         WHERE d.id=?1 AND d.session=?2 AND d.thread=?3";
    Ok(db
        .prepare_cached(messages)?
        .query_map([delivery, session, thread], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?)
}

/// The number of the text `session` is recorded as holding of a message, if any.
pub fn held(db: &Connection, session: &str, comment: &str) -> Result<Option<u64>> {
    let held: Option<i64> = db
        .query_row(
            "SELECT amendment FROM workspace_acknowledgements WHERE session=?1 AND comment=?2",
            params![session, comment],
            |r| r.get(0),
        )
        .optional()?;
    Ok(held.map(u64::try_from).transpose()?)
}

pub(crate) fn receivers_of(db: &Connection, session: Option<&str>) -> Result<Vec<Observation>> {
    let mut receivers: Vec<Observation> = journal::store::query(
        db,
        "SELECT document FROM workspace_receivers WHERE ?1 IS NULL OR session=?1 ORDER BY session",
        [session],
    )?;
    for seen in &mut receivers {
        seen.label = generated::receiver_label(seen.receiver);
    }
    Ok(receivers)
}

pub fn started(db: &Connection) -> Result<&'static str> {
    static STARTED: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let now = journal::store::now(db)?;
    Ok(STARTED.get_or_init(|| now))
}

pub(super) fn note(
    db: &Connection,
    session: &str,
    receiver: Receiver,
    detail: String,
    (refused, refusal): (Vec<Message>, Option<Refusal>),
    target: Option<(&str, &str)>,
    missed: Vec<Message>,
) -> Result<()> {
    let started = started(db)?;
    let previous: Vec<Observation> = journal::store::query(
        db,
        "SELECT document FROM workspace_receivers WHERE session=?1",
        [session],
    )?;
    if previous.first().is_some_and(|p| {
        (p.observed_at.as_str() >= started || !missed.is_empty())
            && p.receiver == receiver
            && p.detail == detail
            && p.refused == refused
            && p.refusal == refusal
            && p.missed == missed
    }) {
        return Ok(());
    }
    let observation = Observation {
        session: session.into(),
        receiver,
        label: String::new(),
        detail,
        action: String::new(),
        blocked: false,
        refused,
        refusal,
        missed,
        observed_at: journal::store::now(db)?,
    };
    db.execute("INSERT INTO workspace_receivers(session,document) VALUES (?1,?2) ON CONFLICT(session) DO UPDATE SET document=excluded.document",params![session,serde_json::to_string(&observation)?])?;
    let messages = &observation.refused;
    if !messages.is_empty() {
        let shape = match target {
            Some((base, pane)) if observation.refusal == Some(Refusal::InputBox) => {
                overlord::prompt_shape(base, pane).unwrap_or_else(|| "unavailable".into())
            }
            _ => "not sampled".into(),
        };
        eprintln!(
            "ac delivery refused session={session:?} messages={} reason={:?} subsequent_prompt={shape}",
            serde_json::to_string(messages)?,
            observation.detail
        );
    } else {
        eprintln!(
            "ac delivery session={session:?} receiver={receiver:?} detail={:?}",
            observation.detail
        );
    }
    Ok(())
}
