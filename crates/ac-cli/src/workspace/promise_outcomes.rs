use super::{Result, promise_generated};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::json;

const PHASES: &[&str] = &[
    "ready",
    "running",
    "waiting",
    "reported",
    "accepted",
    "cancelled",
];

/// What a stored outcome reads against the live store: whether it can be
/// judged at all and whether what it bound has happened.
pub(crate) struct OutcomeRead {
    pub(crate) checkable: bool,
    pub(crate) holds: bool,
}

pub(crate) fn outcome_read(
    db: &Connection,
    kind: &Option<String>,
    reference: &Option<String>,
    phase: &Option<String>,
) -> Result<OutcomeRead> {
    let kind_str: Option<&str> = kind.as_deref().map(str::trim);
    let ref_str: Option<&str> = reference.as_deref().map(str::trim);
    let phase_str: Option<&str> = phase.as_deref().map(str::trim);
    if kind_str.is_none_or(|k| k.is_empty()) || ref_str.is_none_or(|s| s.is_empty()) {
        let bound =
            kind_str.is_some_and(|k| !k.is_empty()) || ref_str.is_some_and(|r| !r.is_empty());
        return Ok(OutcomeRead {
            checkable: promise_generated::promise_outcome_checkable(bound, false, false, false),
            holds: false,
        });
    }
    let kind_value = kind_str.unwrap();
    let ref_value = ref_str.unwrap();
    let kind_valid = promise_generated::promise_outcome_kind(kind_value);
    let (found, matched, phase_valid): (bool, bool, bool) = match kind_value {
        "task" => {
            let row: Option<Option<String>> = db
                .query_row(
                    "SELECT json_extract(document,'$.state.phase') FROM tasks WHERE id=?1",
                    [ref_value],
                    |r| r.get(0),
                )
                .optional()?;
            match row {
                Some(phase_row) => {
                    let task_phase = phase_row.as_deref().unwrap_or("");
                    let valid = phase_str.is_some_and(|p| PHASES.contains(&p));
                    (true, valid && task_phase == phase_str.unwrap(), valid)
                }
                None => (false, false, phase_str.is_some_and(|p| PHASES.contains(&p))),
            }
        }
        "comment" => {
            let found: bool = db.query_row(
                "SELECT EXISTS(SELECT 1 FROM workspace_comments WHERE id=?1)",
                [ref_value],
                |r| r.get(0),
            )?;
            (found, found, true)
        }
        "commit" => {
            let hash = ref_value.len() == 40 && ref_value.bytes().all(|c| c.is_ascii_hexdigit());
            (hash, hash, true)
        }
        _ => (false, false, true),
    };
    let checkable =
        promise_generated::promise_outcome_checkable(true, kind_valid, found, phase_valid);
    let holds = promise_generated::promise_outcome_holds(checkable, matched);
    Ok(OutcomeRead { checkable, holds })
}

/// Close every open bound promise whose observed outcome now exactly matches
/// what it bound. The close records the matching record id as evidence, so it
/// is an evidenced close, never a silent one. The promise bound by this very
/// write (create or rebind) is skipped: fixing a condition rejudges it without
/// closing it, and the new condition takes effect on the next write.
pub(crate) fn close_matching_outcomes(db: &Connection, at: &str, skip: Option<&str>) -> Result<()> {
    let mut stmt = db.prepare("SELECT p.id,c.thread,c.actor,p.outcome_kind,p.outcome_reference,p.outcome_phase FROM workspace_promises p JOIN workspace_comments c ON c.id=p.id WHERE p.resolution IS NULL AND p.outcome_kind IS NOT NULL AND p.outcome_reference IS NOT NULL ORDER BY c.sequence")?;
    let candidates = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, Option<String>>(3)?,
            r.get::<_, Option<String>>(4)?,
            r.get::<_, Option<String>>(5)?,
        ))
    })?;
    for row in candidates {
        let (id, thread, actor, kind, reference, phase) = row?;
        if Some(id.as_str()) == skip {
            continue;
        }
        let read = outcome_read(db, &kind, &reference, &phase)?;
        if !promise_generated::promise_auto_close(
            true,
            reference.is_some(),
            read.checkable,
            read.holds,
        ) {
            continue;
        }
        let reference = reference.unwrap_or_default();
        let comment_id = format!("auto-close-{id}");
        let body = format!("Promise {id} fulfilled: {reference}");
        let record = json!({"provider":"ac.workspace","actor":actor,"parent":thread,"body":body});
        let event = crate::conversations::Event {
            id: comment_id.clone(),
            timestamp: at.into(),
            kind: "message".into(),
            role: "assistant".into(),
            origin: "ac.workspace".into(),
            content: vec![json!({"type":"text","text":body})],
            record,
        };
        let encoded = serde_json::to_string(&event)?;
        let digest = crate::storage::digest(encoded.as_bytes());
        db.execute(
            "INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest) VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![comment_id, thread, actor, body, at, encoded, digest],
        )?;
        db.execute(
            "UPDATE workspace_promises SET resolution=?2,evidence=?3 WHERE id=?1 AND resolution IS NULL",
            params![id, comment_id, reference],
        )?;
    }
    Ok(())
}
