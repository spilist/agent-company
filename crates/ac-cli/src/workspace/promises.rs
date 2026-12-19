use super::{
    Result, board::generated::report_bound, generated::Facts, operations, promise_generated,
    promise_outcomes::outcome_read, threads, types::*,
};
use crate::journal::{store, types::Task};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::{Value, json};
use std::path::Path;

#[derive(Clone, Serialize)]
pub struct Promise {
    pub(crate) id: String,
    pub(crate) thread: String,
    pub(crate) actor: String,
    pub(crate) body: String,
    source: String,
    source_digest: String,
    source_kind: &'static str,
    source_session: Option<String>,
    source_event: Option<String>,
    source_snapshot: Option<String>,
    pub(crate) deadline: String,
    recorded_at: String,
    pub(crate) status: &'static str,
    evidence: Option<String>,
    reason: Option<String>,
    resolution: Option<String>,
    pub(crate) overdue: bool,
    outcome_kind: Option<String>,
    outcome_reference: Option<String>,
    outcome_phase: Option<String>,
    checkable: bool,
    outcome_holds: bool,
    notified_at: Option<String>,
    alert: bool,
}

pub fn authority(db: &Connection, request: &Request, facts: &mut Facts) -> Result<()> {
    super::owed::check_request(db, request, facts.session)?;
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

pub fn execute(db: &Connection, root: &Path, request: &Request, at: &str) -> Result<Value> {
    match &request.command {
        Command::Promise {
            thread,
            body,
            source,
            source_observation,
            utterance,
            deadline,
            outcome_kind,
            outcome_reference,
            outcome_phase,
        } => {
            nonblank_outcome(outcome_kind, "outcome kind")?;
            nonblank_outcome(outcome_reference, "outcome reference")?;
            nonblank_outcome(outcome_phase, "outcome phase")?;
            operations::nonblank(body, "Promise")?;
            if let Some(utterance) = utterance {
                operations::nonblank(utterance, "Utterance")?;
                if source.is_some() {
                    let exists: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_comments WHERE id=?1 AND thread=?2 AND actor<>'commander')",params![utterance,thread],|r|r.get(0))?;
                    if !exists {
                        return Err(
                            "A promise utterance must name an agent comment in this conversation"
                                .into(),
                        );
                    }
                }
            }
            let (source_comment, source_digest, session, event, snapshot) = match (
                source,
                source_observation,
            ) {
                (Some(comment), None) => {
                    let (is_human, same_thread): (bool, bool) = db
                        .query_row(
                            "SELECT actor='commander',thread=?2 FROM workspace_comments WHERE id=?1",
                            params![comment, thread],
                            |r| Ok((r.get(0)?, r.get(1)?)),
                        )
                        .optional()?
                        .unwrap_or((false, false));
                    if !promise_generated::promise_allowed(is_human, same_thread, true) {
                        return Err(
                            "A promise must name a commander message in the same conversation"
                                .into(),
                        );
                    }
                    let digest = db.query_row("SELECT COALESCE((SELECT digest FROM workspace_amendments WHERE comment=c.id ORDER BY sequence DESC LIMIT 1),c.digest) FROM workspace_comments c WHERE id=?1", [comment], |r| r.get(0))?;
                    (comment.clone(), digest, None, None, None)
                }
                (None, Some(observed)) => {
                    crate::journal::intent::preserved(db, root, observed)?;
                    (
                        request.key.clone(),
                        observed.snapshot.clone(),
                        Some(observed.session.clone()),
                        Some(observed.event.clone()),
                        Some(observed.snapshot.clone()),
                    )
                }
                _ => {
                    return Err(
                        "A promise names exactly one comment or preserved conversation source"
                            .into(),
                    );
                }
            };
            let valid: bool = db.query_row(
                "SELECT length(?1)=20 AND strftime('%Y-%m-%dT%H:%M:%SZ',?1,'+0 seconds')=?1",
                [deadline],
                |r| Ok(r.get::<_, Option<bool>>(0)?.unwrap_or(false)),
            )?;
            if !valid {
                return Err("Deadline must be UTC in YYYY-MM-DDTHH:MM:SSZ format".into());
            }
            operations::append_comment(db, request, thread, body, at)?;
            db.execute(
                "INSERT INTO workspace_promises(id,source,source_digest,deadline,outcome_kind,outcome_reference,outcome_phase) VALUES (?1,?2,?3,?4,?5,?6,?7)",
                params![request.key, source_comment, source_digest, deadline, outcome_kind, outcome_reference, outcome_phase],
            )?;
            if let Some(utterance) = utterance {
                db.execute(
                    "INSERT INTO workspace_promise_utterances(promise,utterance) VALUES (?1,?2)",
                    params![request.key, utterance],
                )?;
            }
            if let (Some(session), Some(event), Some(snapshot)) = (session, event, snapshot) {
                db.execute("INSERT INTO workspace_promise_sources(promise,session,event,snapshot) VALUES (?1,?2,?3,?4)", params![request.key, session, event, snapshot])?;
            }
            if source.is_some() {
                link_outcome(
                    db,
                    &request.key,
                    thread,
                    &source_comment,
                    "answered",
                    &request.key,
                    None,
                )?;
            }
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
            if !promise_generated::promise_resolution(is_open, true, has_evidence, has_reason) {
                return Err("An open promise needs exactly one nonblank evidence reference or withdrawal reason".into());
            }
            if let Some(e) = evidence.as_ref().filter(|_| has_evidence) {
                let (kind, bound_ref, phase): (Option<String>, Option<String>, Option<String>) =
                    db.query_row("SELECT outcome_kind,outcome_reference,outcome_phase FROM workspace_promises WHERE id=?1", [promise], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
                let read = outcome_read(db, thread, &kind, &bound_ref, &phase)?;
                if !read.checkable {
                    return Err("The bound outcome cannot be checked; fix the condition or withdraw the promise".into());
                }
                if !promise_generated::evidence_matches_bound(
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
                if !promise_generated::evidence_reference(exists, hash) {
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
            if !promise_generated::promise_rebind(is_open, true) {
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
        Command::DismissPromiseFinding {
            thread,
            finding,
            reason,
        } => super::promise_findings::dismiss(db, &request.actor, thread, finding, reason, at),
        _ => Err("A promise operation is required".into()),
    }
}

pub fn project(db: &Connection, threads: &[Thread]) -> Result<Vec<Promise>> {
    let mut stmt = db.prepare("SELECT c.id,c.thread,c.actor,c.body,p.source,p.deadline,c.recorded_at,p.evidence,p.reason,p.resolution,CAST(strftime('%s',p.deadline) AS INTEGER),CAST(strftime('%s','now') AS INTEGER),p.source_digest,COALESCE((SELECT body FROM workspace_amendments WHERE comment=c.id ORDER BY sequence DESC LIMIT 1),c.body),p.outcome_kind,p.outcome_reference,p.outcome_phase,p.notified_at,s.session,s.event,s.snapshot FROM workspace_promises p JOIN workspace_comments c ON c.id=p.id LEFT JOIN workspace_promise_sources s ON s.promise=p.id ORDER BY c.sequence")?;
    let mut promises = Vec::new();
    let rows = stmt.query_map([], |r| {
        let evidence: Option<String> = r.get(7)?;
        let reason: Option<String> = r.get(8)?;
        let resolution: Option<String> = r.get(9)?;
        let status = match promise_generated::promise_status(
            resolution.is_some(),
            evidence.as_ref().is_some_and(|s| !s.trim().is_empty()),
        ) {
            promise_generated::PromiseStatus::Open_ => "open",
            promise_generated::PromiseStatus::Fulfilled => "fulfilled",
            promise_generated::PromiseStatus::Withdrawn => "withdrawn",
        };
        let overdue = promise_generated::promise_overdue(
            resolution.is_none(),
            u64::try_from(r.get::<_, i64>(10)?).unwrap_or(0),
            u64::try_from(r.get::<_, i64>(11)?).unwrap_or(0),
        );
        Ok(Promise {
            id: r.get(0)?,
            thread: r.get(1)?,
            actor: r.get(2)?,
            body: r.get(13)?,
            source: match r.get::<_, Option<String>>(18)? {
                Some(session) => format!("{session}:{}", r.get::<_, String>(19)?),
                None => r.get(4)?,
            },
            source_digest: r.get(12)?,
            source_kind: if r.get::<_, Option<String>>(18)?.is_some() {
                "conversation"
            } else {
                "comment"
            },
            source_session: r.get(18)?,
            source_event: r.get(19)?,
            source_snapshot: r.get(20)?,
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
            &promise.thread,
            &promise.outcome_kind,
            &promise.outcome_reference,
            &promise.outcome_phase,
        )?;
        promise.checkable = read.checkable;
        promise.outcome_holds = read.holds;
        promise.alert = promise_generated::promise_overdue_alert(
            promise.status == "open",
            promise.overdue,
            promise.notified_at.is_some(),
        );
        promises.push(promise);
    }
    Ok(visible(promises, threads, |p| &p.thread))
}

pub(super) fn visible<T>(
    rows: Vec<T>,
    threads: &[Thread],
    thread: impl Fn(&T) -> &String,
) -> Vec<T> {
    rows.into_iter()
        .filter(|row| threads.iter().any(|t| &t.id == thread(row)))
        .collect()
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
    if !promise_generated::promise_allowed(source_valid, true, true)
        || !promise_generated::outcome_kind(kind)
    {
        return Err(
            "An outcome needs a commander message in this conversation and a valid outcome kind"
                .into(),
        );
    }
    if !promise_generated::outcome_reason(
        kind == "declined",
        reason.is_some_and(|s| !s.trim().is_empty()),
    ) {
        return Err("A declined outcome requires a nonblank reason".into());
    }
    let reference_valid: bool = if kind == "work" {
        db.query_row(
            "SELECT EXISTS(SELECT 1 FROM tasks WHERE id=?1)",
            params![reference],
            |r| r.get(0),
        )?
    } else {
        db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_comments WHERE id=?1 AND thread=?2 AND actor!='commander' AND length(trim(body))>0)",params![reference,thread],|r|r.get(0))?
    };
    if !reference_valid {
        return Err("Outcome must reference an existing agent response or task created in this conversation".into());
    }
    let source_digest: String = db.query_row("SELECT COALESCE((SELECT digest FROM workspace_amendments WHERE comment=c.id ORDER BY sequence DESC LIMIT 1),c.digest) FROM workspace_comments c WHERE id=?1",[source],|r|r.get(0))?;
    db.execute("INSERT INTO workspace_message_outcomes(id,thread,source,kind,reference,reason) VALUES (?1,?2,?3,?4,?5,?6)",params![id,thread,source,kind,reference,reason])?;
    db.execute(
        "INSERT INTO workspace_message_outcome_sources(outcome,source_digest) VALUES (?1,?2)",
        params![id, source_digest],
    )?;
    Ok(())
}

/// Bound outcomes are checked on writes. The schedule owns unbound deadlines.
/// The report a comment may answer, with that report's commit as recorded on the report
/// itself. A comment naming a report must name one that exists and belongs to the work
/// the comment's conversation is about: the conversation's own task, or, for a goal
/// conversation, one of the goal's tasks. A report of another work never binds.
fn report_anchor(
    db: &Connection,
    thread: &str,
    report: &Option<String>,
) -> Result<Option<(String, Option<String>)>> {
    let Some(report) = report else {
        return Ok(None);
    };
    let candidates: Vec<Task> = match threads::target(db, thread)? {
        Target::Task { id } => vec![store::load(
            db,
            "SELECT document FROM tasks WHERE id=?1",
            &id,
        )?],
        Target::Mission { id } => {
            store::query(db, "SELECT document FROM tasks WHERE mission=?1", [&id])?
        }
        _ => {
            return Err("A comment may only bind to a report of the same work".into());
        }
    };
    let named_report = candidates
        .iter()
        .flat_map(|task| task.reports.iter())
        .find(|r| r.id == *report);
    // A report found among the conversation's own work exists and is of the same work;
    // a report of another work is not found here and never binds.
    let bound = report_bound(true, named_report.is_some(), named_report.is_some());
    if !bound {
        return Err("A comment may only bind to a report of the same work".into());
    }
    let named_report = named_report.unwrap();
    Ok(Some((report.clone(), named_report.commit.clone())))
}

pub fn comment(db: &Connection, request: &Request, at: &str) -> Result<Value> {
    let Command::Comment {
        thread,
        body,
        images,
        in_reply_to,
        reply_digest,
        outcome,
        reason,
        report,
        ..
    } = &request.command
    else {
        return Err("A comment is required".into());
    };
    if outcome.is_some() && in_reply_to.is_none() {
        return Err("A response outcome needs its commander message".into());
    }
    if !promise_generated::reply_kind(outcome.as_deref().unwrap_or("answered")) {
        return Err("A reply outcome must be answered or declined".into());
    }
    let anchor = report_anchor(db, thread, report)?;
    operations::append_anchored(
        db,
        request,
        thread,
        body,
        images.as_deref().unwrap_or(&[]),
        anchor
            .as_ref()
            .map(|(report, commit)| (report.as_str(), commit.as_deref())),
        at,
    )?;
    if let Some(digest) = reply_digest {
        let source = in_reply_to
            .as_deref()
            .ok_or("A peer reply needs the request comment")?;
        super::owed::answer(db, request, thread, source, digest)?;
    } else if let Some(source) = in_reply_to {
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
