use super::Result;
use super::promise_candidates::{self, Candidate};
use super::promise_detection::{Classification, Judge};
use crate::storage;
use rusqlite::{Connection, OptionalExtension, params};
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

pub(crate) const MIGRATION: &str = r#"
CREATE TABLE IF NOT EXISTS workspace_promise_sources (
    promise TEXT PRIMARY KEY REFERENCES workspace_promises(id),
    session TEXT NOT NULL,
    event TEXT NOT NULL,
    snapshot TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS workspace_promise_utterances (
    promise TEXT PRIMARY KEY REFERENCES workspace_promises(id),
    utterance TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS workspace_message_outcome_sources (
    outcome TEXT PRIMARY KEY REFERENCES workspace_message_outcomes(id),
    source_digest TEXT NOT NULL
);
INSERT OR IGNORE INTO workspace_message_outcome_sources(outcome,source_digest)
SELECT o.id, COALESCE((SELECT digest FROM workspace_amendments WHERE comment=c.id ORDER BY sequence DESC LIMIT 1),c.digest)
FROM workspace_message_outcomes o JOIN workspace_comments c ON c.id=o.source;
CREATE TABLE IF NOT EXISTS workspace_promise_screenings (
    id TEXT PRIMARY KEY,
    candidate TEXT NOT NULL,
    source_session TEXT NOT NULL,
    source_event TEXT NOT NULL,
    source_snapshot TEXT NOT NULL,
    source_text TEXT NOT NULL,
    utterance_kind TEXT NOT NULL CHECK (utterance_kind IN ('comment','conversation')),
    utterance_ref TEXT NOT NULL,
    utterance_digest TEXT NOT NULL,
    utterance_text TEXT NOT NULL,
    thread TEXT,
    evaluator TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('pending','done')),
    classification TEXT CHECK (classification IS NULL OR classification IN ('promise','not_promise','suppressed','error')),
    probability REAL CHECK (probability IS NULL OR (probability >= 0.0 AND probability <= 1.0)),
    recorded_at TEXT NOT NULL,
    attempts INTEGER NOT NULL DEFAULT 0,
    single_utterance INTEGER NOT NULL DEFAULT 1,
    UNIQUE (source_session, source_event, source_snapshot, utterance_kind, utterance_ref, utterance_digest, evaluator)
);
CREATE TABLE IF NOT EXISTS workspace_promise_finding_dispositions (
    sequence INTEGER PRIMARY KEY,
    candidate TEXT NOT NULL,
    actor TEXT NOT NULL,
    reason TEXT NOT NULL,
    recorded_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS workspace_promise_screen_cursors (
    evaluator TEXT NOT NULL,
    kind TEXT NOT NULL,
    after_sequence INTEGER NOT NULL,
    PRIMARY KEY (evaluator, kind)
);
PRAGMA user_version = 28;
"#;

pub(crate) const THRESHOLD: f64 = 0.8;
pub(crate) fn evaluator() -> String {
    format!("unrecorded-promise/{}/v1", crate::decisions::MODEL)
}
const PAGE: i64 = 64;
static SCREEN_LOCK: Mutex<()> = Mutex::new(());

fn key(candidate: &Candidate, evaluator: &str) -> String {
    format!(
        "{}\n{}\n{}\n{}\n{}\n{}\n{}",
        candidate.source.session,
        candidate.source.event,
        candidate.source.snapshot,
        candidate.utterance_kind,
        candidate.utterance_ref,
        candidate.utterance_digest,
        evaluator
    )
}

fn suppressed(db: &Connection, candidate: &Candidate, candidate_id: &str) -> Result<bool> {
    if super::promise_findings::dismissed_candidate(db, candidate_id)? {
        return Ok(true);
    }
    super::promise_findings::recorded_source(
        db,
        &candidate.source,
        &candidate.utterance_ref,
        &candidate.utterance_text,
        candidate.single_utterance,
    )
}

fn cursor(db: &Connection, evaluator: &str, kind: &str) -> Result<i64> {
    Ok(db
        .query_row(
            "SELECT after_sequence FROM workspace_promise_screen_cursors WHERE evaluator=?1 AND kind=?2",
            params![evaluator, kind],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or(0))
}

fn set_cursor(db: &Connection, evaluator: &str, kind: &str, after: i64) -> Result<()> {
    db.execute(
        "INSERT INTO workspace_promise_screen_cursors(evaluator,kind,after_sequence) VALUES (?1,?2,?3)
         ON CONFLICT(evaluator,kind) DO UPDATE SET after_sequence=excluded.after_sequence",
        params![evaluator, kind, after],
    )?;
    Ok(())
}

fn persist_results(tx: &Connection, results: &[(String, &str, f64)], at: &str) -> Result<()> {
    for (id, classification, probability) in results {
        tx.execute(
            "UPDATE workspace_promise_screenings SET status='done',classification=?2,probability=?3,attempts=attempts+1,recorded_at=?4 WHERE id=?1 AND status='pending'",
            params![id, classification, probability, at],
        )?;
    }
    Ok(())
}

const MAX_ATTEMPTS: i64 = 3;

pub(crate) fn screen(root: &Path, judge: &dyn Judge, evaluator: &str) -> Result<usize> {
    let _guard = SCREEN_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut write = storage::database(&root.join("journal.sqlite3"))?;
    {
        let tx = crate::journal::store::begin(&mut write)?;
        tx.execute(
            "DELETE FROM workspace_promise_screenings WHERE status='pending' AND recorded_at < strftime('%Y-%m-%dT%H:%M:%SZ','now','-1 hour')",
            [],
        )?;
        tx.commit()?;
    }
    let read = storage::read_database(&root.join("journal.sqlite3"))?;
    let ws_after = cursor(&read, evaluator, "comment")?;
    let amend_after = cursor(&read, evaluator, "comment_amendment")?;
    let amend_seq = cursor(&read, evaluator, "comment_amendment_seq")?;
    let conv_after = cursor(&read, evaluator, "conversation")?;
    let ws_page = promise_candidates::workspace(&read, ws_after, amend_after, amend_seq, PAGE)?;
    let conv_page = promise_candidates::conversation(&read, root, conv_after, PAGE)?;
    drop(read);
    let candidates: Vec<Candidate> = ws_page
        .candidates
        .into_iter()
        .chain(conv_page.candidates)
        .collect();
    let at: String = write.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |r| {
        r.get(0)
    })?;
    let tx = crate::journal::store::begin(&mut write)?;
    let mut claimed: Vec<(String, String, Candidate)> = Vec::new();
    let mut completed = 0usize;
    for candidate in candidates {
        let candidate_id = super::promise_findings::candidate_key(
            &candidate.source,
            candidate.utterance_kind,
            &candidate.utterance_ref,
            &candidate.utterance_digest,
        );
        let id = storage::digest(key(&candidate, evaluator).as_bytes());
        let is_suppressed = suppressed(&tx, &candidate, &candidate_id)?;
        let existing: Option<String> = tx
            .query_row(
                "SELECT status FROM workspace_promise_screenings WHERE id=?1",
                [&id],
                |r| r.get(0),
            )
            .optional()?;
        match existing.as_deref() {
            Some("done") => {}
            Some("pending") if is_suppressed => {
                let changed = tx.execute(
                    "UPDATE workspace_promise_screenings SET status='done',classification='suppressed',probability=0.0,attempts=attempts+1,recorded_at=?2 WHERE id=?1 AND status='pending'",
                    params![id, at],
                )?;
                completed += changed;
            }
            Some("pending") => claimed.push((id, candidate_id, candidate)),
            _ if is_suppressed => {
                tx.execute(
                    "INSERT OR IGNORE INTO workspace_promise_screenings(id,candidate,source_session,source_event,source_snapshot,source_text,utterance_kind,utterance_ref,utterance_digest,utterance_text,thread,evaluator,status,classification,probability,recorded_at,single_utterance) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,'done','suppressed',0.0,?13,?14)",
                    params![
                        id,
                        candidate_id,
                        candidate.source.session,
                        candidate.source.event,
                        candidate.source.snapshot,
                        candidate.source_text,
                        candidate.utterance_kind,
                        candidate.utterance_ref,
                        candidate.utterance_digest,
                        candidate.utterance_text,
                        candidate.thread,
                        evaluator,
                        at,
                        i64::from(candidate.single_utterance)
                    ],
                )?;
                completed += 1;
            }
            _ => {
                tx.execute(
                    "INSERT OR IGNORE INTO workspace_promise_screenings(id,candidate,source_session,source_event,source_snapshot,source_text,utterance_kind,utterance_ref,utterance_digest,utterance_text,thread,evaluator,status,recorded_at,single_utterance) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,'pending',?13,?14)",
                    params![
                        id,
                        candidate_id,
                        candidate.source.session,
                        candidate.source.event,
                        candidate.source.snapshot,
                        candidate.source_text,
                        candidate.utterance_kind,
                        candidate.utterance_ref,
                        candidate.utterance_digest,
                        candidate.utterance_text,
                        candidate.thread,
                        evaluator,
                        at,
                        i64::from(candidate.single_utterance)
                    ],
                )?;
                claimed.push((id, candidate_id, candidate));
            }
        }
    }
    tx.commit()?;
    let mut results = Vec::new();
    let mut failures: Vec<String> = Vec::new();
    let mut first_error: Option<String> = None;
    for (id, _, candidate) in &claimed {
        match judge.assess(&candidate.utterance_text) {
            Ok(assessment)
                if assessment.probability.is_finite()
                    && (0.0..=1.0).contains(&assessment.probability) =>
            {
                let classification = match assessment.classification {
                    Classification::Promise => "promise",
                    Classification::NotPromise => "not_promise",
                };
                results.push((id.clone(), classification, assessment.probability));
            }
            Ok(_) => {
                first_error.get_or_insert_with(|| {
                    "Promise screening probability must be between zero and one".to_owned()
                });
                failures.push(id.clone());
            }
            Err(error) => {
                first_error.get_or_insert_with(|| error.to_string());
                failures.push(id.clone());
            }
        }
    }
    let tx = crate::journal::store::begin(&mut write)?;
    persist_results(&tx, &results, &at)?;
    for id in &failures {
        tx.execute(
            "UPDATE workspace_promise_screenings SET attempts=attempts+1,recorded_at=?2 WHERE id=?1 AND status='pending'",
            params![id, at],
        )?;
        let attempts: i64 = tx.query_row(
            "SELECT attempts FROM workspace_promise_screenings WHERE id=?1",
            [id],
            |r| r.get(0),
        )?;
        if attempts >= MAX_ATTEMPTS {
            tx.execute(
                "UPDATE workspace_promise_screenings SET status='done',classification='error',probability=NULL WHERE id=?1 AND status='pending'",
                [id],
            )?;
        }
    }
    let pending: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_promise_screenings WHERE status='pending' AND evaluator=?1)",
        [evaluator],
        |r| r.get(0),
    )?;
    if !pending {
        set_cursor(&tx, evaluator, "comment", ws_page.next)?;
        set_cursor(&tx, evaluator, "comment_amendment", ws_page.next_amendment)?;
        set_cursor(
            &tx,
            evaluator,
            "comment_amendment_seq",
            ws_page.next_amendment_seq,
        )?;
        set_cursor(&tx, evaluator, "conversation", conv_page.next)?;
    }
    tx.commit()?;
    if let Some(error) = first_error {
        return Err(error.into());
    }
    Ok(completed + results.len())
}

fn configured_judge() -> Option<&'static dyn Judge> {
    super::promise_judge::configured()
}

pub(crate) fn tick(root: &Path) -> Result<Option<Duration>> {
    if let Some(judge) = configured_judge() {
        let evaluator = evaluator();
        screen(root, judge, &evaluator)?;
    }
    Ok(Some(Duration::from_secs(300)))
}
