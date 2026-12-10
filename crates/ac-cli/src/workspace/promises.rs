use super::{
    Result,
    generated::{self, Facts},
    operations,
    types::*,
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::{Value, json};

#[derive(Serialize)]
pub struct Promise {
    id: String,
    thread: String,
    actor: String,
    body: String,
    source: String,
    source_digest: String,
    deadline: String,
    recorded_at: String,
    status: &'static str,
    evidence: Option<String>,
    reason: Option<String>,
    resolution: Option<String>,
    overdue: bool,
    outcome_kind: Option<String>,
    outcome_reference: Option<String>,
    outcome_phase: Option<String>,
    checkable: bool,
    outcome_holds: bool,
    notified_at: Option<String>,
    alert: bool,
}

pub fn authority(db: &Connection, request: &Request, facts: &mut Facts) -> Result<()> {
    if let Command::ResolvePromise {
        thread, promise, ..
    }
    | Command::RebindPromise {
        thread, promise, ..
    } = &request.command
    {
        facts.author = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM workspace_promises p JOIN workspace_comments c ON c.id=p.id WHERE p.id=?1 AND c.thread=?2 AND c.actor=?3)",
            params![promise, thread, request.actor], |r| r.get(0))?;
    }
    Ok(())
}

/// A supplied outcome field must be nonblank when present, so a stored
/// condition is either absent (unbound) or names something readable.
fn nonblank_outcome(value: &Option<String>, name: &str) -> Result<()> {
    if let Some(v) = value
        && v.trim().is_empty()
    {
        return Err(format!("A bound {name} must be nonblank").into());
    }
    Ok(())
}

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
struct OutcomeRead {
    checkable: bool,
    holds: bool,
}

fn outcome_read(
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
            checkable: generated::promise_outcome_checkable(bound, false, false, false),
            holds: false,
        });
    }
    let kind_value = kind_str.unwrap();
    let ref_value = ref_str.unwrap();
    let kind_valid = generated::promise_outcome_kind(kind_value);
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
    let checkable = generated::promise_outcome_checkable(true, kind_valid, found, phase_valid);
    let holds = generated::promise_outcome_holds(checkable, matched);
    Ok(OutcomeRead { checkable, holds })
}

pub fn execute(db: &Connection, request: &Request, at: &str) -> Result<Value> {
    match &request.command {
        Command::Promise {
            thread,
            body,
            source,
            deadline,
            outcome_kind,
            outcome_reference,
            outcome_phase,
        } => {
            nonblank_outcome(outcome_kind, "outcome kind")?;
            nonblank_outcome(outcome_reference, "outcome reference")?;
            nonblank_outcome(outcome_phase, "outcome phase")?;
            operations::nonblank(body, "Promise")?;
            let (is_human, same_thread): (bool, bool) = db
                .query_row(
                    "SELECT actor='commander',thread=?2 FROM workspace_comments WHERE id=?1",
                    params![source, thread],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?
                .unwrap_or((false, false));
            if !generated::promise_allowed(is_human, same_thread, true) {
                return Err(
                    "A promise must name a commander message in the same conversation".into(),
                );
            }
            let valid: bool = db.query_row(
                "SELECT length(?1)=20 AND strftime('%Y-%m-%dT%H:%M:%SZ',?1,'+0 seconds')=?1",
                [deadline],
                |r| Ok(r.get::<_, Option<bool>>(0)?.unwrap_or(false)),
            )?;
            if !valid {
                return Err("Deadline must be UTC in YYYY-MM-DDTHH:MM:SSZ format".into());
            }
            let source_digest: String = db.query_row("SELECT COALESCE((SELECT digest FROM workspace_amendments WHERE comment=c.id ORDER BY sequence DESC LIMIT 1),c.digest) FROM workspace_comments c WHERE id=?1", [source], |r| r.get(0))?;
            operations::append_comment(db, request, thread, body, at)?;
            db.execute(
                "INSERT INTO workspace_promises(id,source,source_digest,deadline,outcome_kind,outcome_reference,outcome_phase) VALUES (?1,?2,?3,?4,?5,?6,?7)",
                params![request.key, source, source_digest, deadline, outcome_kind, outcome_reference, outcome_phase],
            )?;
            link_outcome(
                db,
                &request.key,
                thread,
                source,
                "answered",
                &request.key,
                None,
            )?;
            Ok(json!({"thread":thread,"comment":request.key,"promise":request.key}))
        }
        Command::ResolvePromise {
            thread,
            promise,
            evidence,
            reason,
        } => {
            let is_open: bool = db.query_row(
                "SELECT resolution IS NULL FROM workspace_promises WHERE id=?1",
                [promise],
                |r| r.get(0),
            )?;
            let has_evidence = evidence.as_ref().is_some_and(|s| !s.trim().is_empty());
            let has_reason = reason.as_ref().is_some_and(|s| !s.trim().is_empty());
            if !generated::promise_resolution(is_open, true, has_evidence, has_reason) {
                return Err("An open promise needs exactly one nonblank evidence reference or withdrawal reason".into());
            }
            if let Some(e) = evidence.as_ref().filter(|_| has_evidence) {
                let (kind, bound_ref, phase): (Option<String>, Option<String>, Option<String>) =
                    db.query_row("SELECT outcome_kind,outcome_reference,outcome_phase FROM workspace_promises WHERE id=?1", [promise], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
                let read = outcome_read(db, &kind, &bound_ref, &phase)?;
                if !read.checkable {
                    return Err("The bound outcome cannot be checked; fix the condition or withdraw the promise".into());
                }
                if !generated::evidence_matches_bound(
                    bound_ref.is_some(),
                    bound_ref.as_deref().unwrap_or(""),
                    e,
                ) {
                    return Err("Evidence must name the outcome this promise is bound to".into());
                }
                if bound_ref.is_some() && !read.holds {
                    return Err("The bound outcome has not happened yet".into());
                }
                let exists: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM tasks WHERE id=?1) OR EXISTS(SELECT 1 FROM workspace_comments WHERE id=?1)", [e], |r| r.get(0))?;
                let hash = e.len() == 40 && e.bytes().all(|c| c.is_ascii_hexdigit());
                if !generated::evidence_reference(exists, hash) {
                    return Err("Evidence must be an existing task or comment ID or a full 40-character commit ID".into());
                }
            }
            let body = if let Some(e) = evidence.as_ref().filter(|_| has_evidence) {
                format!("Promise {promise} fulfilled: {e}")
            } else {
                format!(
                    "Promise {promise} withdrawn: {}",
                    reason.as_deref().unwrap_or_default()
                )
            };
            operations::append_comment(db, request, thread, &body, at)?;
            db.execute(
                "UPDATE workspace_promises SET resolution=?2,evidence=?3,reason=?4 WHERE id=?1",
                params![promise, request.key, evidence, reason],
            )?;
            Ok(json!({"thread":thread,"promise":promise,"resolution":request.key}))
        }
        Command::RebindPromise {
            thread,
            promise,
            outcome_kind,
            outcome_reference,
            outcome_phase,
        } => {
            nonblank_outcome(outcome_kind, "outcome kind")?;
            nonblank_outcome(outcome_reference, "outcome reference")?;
            nonblank_outcome(outcome_phase, "outcome phase")?;
            let is_open: bool = db.query_row(
                "SELECT resolution IS NULL FROM workspace_promises WHERE id=?1",
                [promise],
                |r| r.get(0),
            )?;
            if !generated::promise_rebind(is_open, true) {
                return Err("Only an open promise of its owner can be rebound".into());
            }
            db.execute(
                "UPDATE workspace_promises SET outcome_kind=?2,outcome_reference=?3,outcome_phase=?4 WHERE id=?1",
                params![promise, outcome_kind, outcome_reference, outcome_phase],
            )?;
            Ok(json!({"thread":thread,"promise":promise}))
        }
        Command::MessageOutcome {
            thread,
            source,
            kind,
            reference,
            reason,
        } => {
            link_outcome(
                db,
                &request.key,
                thread,
                source,
                kind,
                reference,
                reason.as_deref(),
            )?;
            Ok(json!({"thread":thread,"source":source,"kind":kind,"reference":reference}))
        }
        _ => Err("A promise operation is required".into()),
    }
}

pub fn project(db: &Connection, threads: &[Thread]) -> Result<Vec<Promise>> {
    let mut stmt = db.prepare("SELECT c.id,c.thread,c.actor,c.body,p.source,p.deadline,c.recorded_at,p.evidence,p.reason,p.resolution,CAST(strftime('%s',p.deadline) AS INTEGER),CAST(strftime('%s','now') AS INTEGER),p.source_digest,COALESCE((SELECT body FROM workspace_amendments WHERE comment=c.id ORDER BY sequence DESC LIMIT 1),c.body),p.outcome_kind,p.outcome_reference,p.outcome_phase,p.notified_at FROM workspace_promises p JOIN workspace_comments c ON c.id=p.id ORDER BY c.sequence")?;
    let mut promises = Vec::new();
    let rows = stmt.query_map([], |r| {
        let evidence: Option<String> = r.get(7)?;
        let reason: Option<String> = r.get(8)?;
        let resolution: Option<String> = r.get(9)?;
        let status = match generated::promise_status(
            resolution.is_some(),
            evidence.as_ref().is_some_and(|s| !s.trim().is_empty()),
        ) {
            generated::PromiseStatus::Open_ => "open",
            generated::PromiseStatus::Fulfilled => "fulfilled",
            generated::PromiseStatus::Withdrawn => "withdrawn",
        };
        let overdue = generated::promise_overdue(
            resolution.is_none(),
            u64::try_from(r.get::<_, i64>(10)?).unwrap_or(0),
            u64::try_from(r.get::<_, i64>(11)?).unwrap_or(0),
        );
        Ok(Promise {
            id: r.get(0)?,
            thread: r.get(1)?,
            actor: r.get(2)?,
            body: r.get(13)?,
            source: r.get(4)?,
            source_digest: r.get(12)?,
            deadline: r.get(5)?,
            recorded_at: r.get(6)?,
            status,
            evidence,
            reason,
            overdue,
            outcome_kind: r.get(14)?,
            outcome_reference: r.get(15)?,
            outcome_phase: r.get(16)?,
            checkable: true,
            outcome_holds: false,
            notified_at: r.get(17)?,
            alert: false,
            resolution,
        })
    })?;
    for row in rows {
        let mut promise = row?;
        let read = outcome_read(
            db,
            &promise.outcome_kind,
            &promise.outcome_reference,
            &promise.outcome_phase,
        )?;
        promise.checkable = read.checkable;
        promise.outcome_holds = read.holds;
        promise.alert = generated::promise_overdue_alert(
            promise.status == "open",
            promise.overdue,
            promise.notified_at.is_some(),
        );
        promises.push(promise);
    }
    Ok(visible(promises, threads, |p| &p.thread))
}

fn visible<T>(rows: Vec<T>, threads: &[Thread], thread: impl Fn(&T) -> &String) -> Vec<T> {
    rows.into_iter()
        .filter(|row| threads.iter().any(|t| &t.id == thread(row)))
        .collect()
}

#[derive(Serialize)]
pub struct MessageOutcome {
    thread: String,
    source: String,
    kind: String,
    reference: String,
    reason: Option<String>,
}

pub fn outcomes(db: &Connection, threads: &[Thread]) -> Result<Vec<MessageOutcome>> {
    let mut stmt = db.prepare(
        "SELECT thread,source,kind,reference,reason FROM workspace_message_outcomes ORDER BY rowid",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(MessageOutcome {
            thread: r.get(0)?,
            source: r.get(1)?,
            kind: r.get(2)?,
            reference: r.get(3)?,
            reason: r.get(4)?,
        })
    })?;
    Ok(visible(
        rows.collect::<rusqlite::Result<Vec<_>>>()?,
        threads,
        |p| &p.thread,
    ))
}

/// Link an explicit human source to a response already appended in this transaction.
pub fn link_outcome(
    db: &Connection,
    id: &str,
    thread: &str,
    source: &str,
    kind: &str,
    reference: &str,
    reason: Option<&str>,
) -> Result<()> {
    let source_valid: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_comments WHERE id=?1 AND thread=?2 AND actor='commander')",params![source,thread],|r|r.get(0))?;
    if !generated::promise_allowed(source_valid, true, true) || !generated::outcome_kind(kind) {
        return Err(
            "An outcome needs a commander message in this conversation and a valid outcome kind"
                .into(),
        );
    }
    if !generated::outcome_reason(
        kind == "declined",
        reason.is_some_and(|s| !s.trim().is_empty()),
    ) {
        return Err("A declined outcome requires a nonblank reason".into());
    }
    let reference_valid: bool = if kind == "work" {
        db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_interpretations WHERE json_extract(document,'$.object')=?1 AND thread=?2 AND json_extract(document,'$.kind')='work')",params![reference,thread],|r|r.get(0))?
    } else {
        db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_comments WHERE id=?1 AND thread=?2 AND actor!='commander' AND length(trim(body))>0)",params![reference,thread],|r|r.get(0))?
    };
    if !reference_valid {
        return Err("Outcome must reference an existing agent response or task created in this conversation".into());
    }
    db.execute("INSERT INTO workspace_message_outcomes(id,thread,source,kind,reference,reason) VALUES (?1,?2,?3,?4,?5,?6)",params![id,thread,source,kind,reference,reason])?;
    Ok(())
}

/// Record the single overdue notification for every open promise whose
/// deadline has passed. Later writes keep the first record, so the alert
/// never repeats, and rebinding never clears it.
pub fn mark_overdue(db: &Connection, at: &str) -> Result<()> {
    db.execute(
        "UPDATE workspace_promises SET notified_at=?1 WHERE resolution IS NULL AND notified_at IS NULL AND CAST(strftime('%s',deadline) AS INTEGER) < CAST(strftime('%s',?1) AS INTEGER)",
        [at],
    )?;
    Ok(())
}

pub fn overdue_tag(db: &Connection) -> Result<String> {
    let mut stmt = db.prepare("SELECT resolution IS NULL, CAST(strftime('%s',deadline) AS INTEGER), CAST(strftime('%s','now') AS INTEGER) FROM workspace_promises ORDER BY id")?;
    let values = stmt
        .query_map([], |r| {
            Ok(generated::promise_overdue(
                r.get(0)?,
                u64::try_from(r.get::<_, i64>(1)?).unwrap_or(0),
                u64::try_from(r.get::<_, i64>(2)?).unwrap_or(0),
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(serde_json::to_string(&values)?)
}

pub fn comment(db: &Connection, request: &Request, at: &str) -> Result<Value> {
    let Command::Comment {
        thread,
        body,
        images,
        in_reply_to,
        outcome,
        reason,
    } = &request.command
    else {
        return Err("A comment is required".into());
    };
    if outcome.is_some() && in_reply_to.is_none() {
        return Err("A response outcome needs its commander message".into());
    }
    if !generated::reply_kind(outcome.as_deref().unwrap_or("answered")) {
        return Err("A reply outcome must be answered or declined".into());
    }
    operations::append_with_images(
        db,
        request,
        thread,
        body,
        images.as_deref().unwrap_or(&[]),
        at,
    )?;
    if let Some(source) = in_reply_to {
        link_outcome(
            db,
            &request.key,
            thread,
            source,
            outcome.as_deref().unwrap_or("answered"),
            &request.key,
            reason.as_deref(),
        )?;
    }
    Ok(json!({"thread":thread,"comment":request.key}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overdue_changes_etag_input_without_a_write() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE workspace_promises(id TEXT, resolution TEXT, deadline TEXT); INSERT INTO workspace_promises VALUES('a', NULL, strftime('%Y-%m-%dT%H:%M:%SZ','now','+1 seconds'));").unwrap();
        let before = overdue_tag(&db).unwrap();
        std::thread::sleep(std::time::Duration::from_secs(3));
        let after = overdue_tag(&db).unwrap();
        assert_eq!(before, "[false]");
        assert_eq!(after, "[true]");
    }
}
