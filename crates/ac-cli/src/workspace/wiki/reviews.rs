use super::{Result, types::*};
use crate::{
    journal::{self, types::Task},
    workspace::{board::generated as board, generated, operations::nonblank, types::Request},
};
use rusqlite::{Connection, params};
use std::collections::{BTreeMap, HashSet};

pub fn selection(critique: &Critique) -> Result<()> {
    nonblank(&critique.reason, "Critique selection reason")?;
    if critique.required > 2 {
        return Err("Select zero, one or two independent perspectives".into());
    }
    if critique.required == 1 {
        nonblank(
            critique.exception.as_deref().unwrap_or(""),
            "Why a second perspective cannot supply independent evidence",
        )?;
    }
    Ok(())
}
fn evidence(items: &[journal::Evidence]) -> bool {
    !items.is_empty()
        && items
            .iter()
            .all(|e| !e.reference.trim().is_empty() && !e.observation.trim().is_empty())
}
use super::super::landing::oid;
/// The head a review must name: the task's latest report commit, when the proposal's
/// conversation is about a task whose latest report carries one. `None` means no head is
/// expected (document-only work or a report without a commit). A new head therefore
/// retires the old review even when the proposal itself is unchanged.
fn task_of(db: &Connection, proposal: &Proposal) -> Result<Option<Task>> {
    let target = crate::workspace::threads::target(db, &proposal.thread)?;
    let crate::workspace::types::Target::Task { id } = target else {
        return Ok(None);
    };
    Ok(super::task(db, &id).ok())
}

fn expected_commit<'a>(proposal: &Proposal, task: Option<&'a Task>) -> Option<&'a String> {
    let task = task?;
    let commit = |id: &String| task.reports.iter().find(|r| &r.id == id)?.commit.as_ref();
    task.latest_report
        .as_ref()
        .and_then(commit)
        .or_else(|| commit(proposal.basis.as_ref()?.task.as_ref()?.report.as_ref()?))
}

fn unresolved(entry: &RecordedReview) -> bool {
    entry.review.findings.iter().any(|f| {
        let settled = entry.dispositions.iter().find(|d| d.finding == f.id);
        board::finding_unresolved(
            settled.is_some(),
            settled.is_some_and(|d| {
                matches!(d.decision, Decision::ActBeforeShip | Decision::BundleAnyway)
            }),
            settled.is_some_and(|d| evidence(&d.resolution)),
        )
    })
}
fn blocking(entry: &RecordedReview) -> bool {
    board::review_blocking(
        entry.review.verdict == Verdict::Block,
        entry.review.findings.is_empty(),
        unresolved(entry),
    )
}
fn receipt_key(review: &Review) -> Option<&str> {
    review.receipt.as_deref().map(str::trim)
}
fn eligible(proposal: &Proposal, entry: &RecordedReview, want: Option<&String>) -> bool {
    let review = &entry.review;
    generated::review_eligible(&generated::ReviewFacts {
        subject: proposal.digest == review.digest && proposal.basis.as_ref() == Some(&review.basis),
        independent: !proposal.author_context.is_empty()
            && proposal.author_context != review.context,
        complete: review.complete && evidence(&review.evidence),
        available: review.available && review.verdict != Verdict::Defer,
        disposed: review
            .findings
            .iter()
            .all(|f| entry.dispositions.iter().any(|d| d.finding == f.id)),
        blockers: blocking(entry),
        commit_matches: want == review.commit.as_ref(),
        expects_head: want.is_some(),
        receipt_present: receipt_key(review).is_some_and(|r| !r.is_empty()),
    })
}
fn recorded(db: &Connection, proposal: &str) -> Result<Vec<RecordedReview>> {
    let mut entries: Vec<RecordedReview> = journal::store::query(
        db,
        "SELECT document FROM workspace_reviews WHERE proposal=?1 ORDER BY rowid",
        [proposal],
    )?;
    for entry in &mut entries {
        entry.disposition_history = journal::store::query(
            db,
            "SELECT document FROM workspace_dispositions WHERE review=?1 ORDER BY sequence",
            [&entry.id],
        )?;
        let mut latest = BTreeMap::new();
        for record in &entry.disposition_history {
            for disposition in &record.dispositions {
                latest.insert(disposition.finding.clone(), disposition.clone());
            }
        }
        entry.dispositions = latest.into_values().collect();
    }
    Ok(entries)
}
pub(super) fn digest(reviews: &[RecordedReview]) -> Result<String> {
    let rows: Vec<_> = reviews
        .iter()
        .map(|r| (&r.id, r.disposition_history.len()))
        .collect();
    Ok(crate::storage::digest(&serde_json::to_vec(&rows)?))
}
/// The eligible reviews of distinct contexts and perspectives, in recording order.
fn credited<'a>(
    proposal: &Proposal,
    entries: impl IntoIterator<Item = &'a RecordedReview>,
    want: Option<&String>,
) -> Vec<&'a RecordedReview> {
    let mut receipts = HashSet::new();
    let mut contexts = HashSet::new();
    let mut lenses = HashSet::new();
    entries
        .into_iter()
        .filter(|entry| {
            // Legacy rows may reuse a receipt. Its first citation owns it across
            // the whole proposal, even when that review names a different head.
            receipt_key(&entry.review).is_none_or(|receipt| {
                generated::receipt_accepted(!receipt.is_empty(), !receipts.insert(receipt))
            }) && eligible(proposal, entry, want)
                && contexts.insert(entry.review.context.clone())
                && lenses.insert(entry.review.lens.trim().to_lowercase())
        })
        .collect()
}
pub fn ready(db: &Connection, proposal: &Proposal) -> Result<bool> {
    if proposal.critique.is_none() {
        return Ok(false);
    }
    Ok(assessed(db, proposal, task_of(db, proposal)?.as_ref())?.0)
}

/// Read the history once so the proposal and its status use the same rows.
pub(super) fn assessed(
    db: &Connection,
    proposal: &Proposal,
    task: Option<&Task>,
) -> Result<(bool, Vec<RecordedReview>)> {
    let Some(critique) = &proposal.critique else {
        return Ok((false, recorded(db, &proposal.id)?));
    };
    selection(critique)?;
    let entries = recorded(db, &proposal.id)?;
    let want = expected_commit(proposal, task);
    let ready = generated::review_ready(
        u64::from(critique.required),
        credited(proposal, &entries, want).len() as u64,
        entries.iter().any(blocking),
    );
    Ok((ready, entries))
}
/// The status one report card shows for its own commit, from the reviews recorded with exactly
/// that commit on the proposals of the task's conversations, and the receipt of the first credited one.
/// Each proposal comes with the reviews already read for it, so the board reads them once.
pub fn report_status(
    proposals: &[(&Proposal, &[RecordedReview])],
    commit: Option<&String>,
) -> (board::ReviewStatus, Option<String>) {
    let Some(commit) = commit else {
        return (board::review_status(false, false, false, false), None);
    };
    let (mut blocked, mut delivered_block, mut covered, mut receipt) = (false, false, false, None);
    for (proposal, all) in proposals {
        // A finding left unresolved on any head or plan of the task blocks every card.
        blocked |= all.iter().any(unresolved);
        let entries: Vec<&RecordedReview> = all
            .iter()
            .filter(|e| e.review.commit.as_ref() == Some(commit))
            .collect();
        // A stored block without findings cannot be settled, so it holds only its own head.
        blocked |= entries.iter().any(|e| blocking(e));
        delivered_block |= entries.iter().any(|e| e.review.verdict == Verdict::Block);
        let credited = credited(proposal, *all, Some(commit));
        let needed = proposal
            .critique
            .as_ref()
            .map_or(0, |c| u64::from(c.required));
        if board::review_covered(needed, credited.len() as u64) {
            covered = true;
            receipt = receipt.or_else(|| {
                credited
                    .first()
                    .and_then(|e| receipt_key(&e.review))
                    .map(str::to_owned)
            });
        }
    }
    (
        board::review_status(true, blocked, covered, delivered_block),
        receipt,
    )
}
pub(super) fn cards(
    task: &Task,
    proposals: &[(&Proposal, &[RecordedReview])],
) -> impl Iterator<Item = ReportReview> {
    task.reports.iter().map(move |report| {
        let (status, receipt) = report_status(proposals, report.commit.as_ref());
        ReportReview {
            task: task.id.clone(),
            report: report.id.clone(),
            status,
            receipt,
        }
    })
}
pub fn record(
    db: &Connection,
    request: &Request,
    proposal: &Proposal,
    review: &Review,
    at: &str,
) -> Result<serde_json::Value> {
    if proposal.digest != review.digest || proposal.basis.as_ref() != Some(&review.basis) {
        return Err(
            "Review subject differs from the immutable proposal, content or conversation basis"
                .into(),
        );
    }
    nonblank(&review.context, "Independent context")?;
    nonblank(&review.lens, "Review perspective")?;
    nonblank(
        &review.unread,
        "Unread scope, including an explicit none when appropriate",
    )?;
    if review.context.trim() != review.context || review.context == proposal.author_context {
        return Err("The review must identify a context independent of its author, without surrounding whitespace".into());
    }
    if let Some(commit) = review.commit.as_ref()
        && !oid(commit)
    {
        return Err("Review commit must be a full lowercase Git object ID".into());
    }
    if let Some(receipt) = receipt_key(review) {
        let saved: Vec<String> = journal::store::query(
            db,
            "SELECT document -> 'receipt' FROM workspace_reviews WHERE proposal=?1 AND json_type(document,'$.receipt')='text'",
            [&proposal.id],
        )?;
        let cited = saved.iter().any(|other| other.trim() == receipt);
        if !generated::receipt_accepted(!receipt.is_empty(), cited) {
            return Err("A review receipt must point to this review's own saved result, which no other review of the proposal cites".into());
        }
    }
    let task = task_of(db, proposal)?;
    let want = expected_commit(proposal, task.as_ref());
    let named = match (&review.commit, &task) {
        (Some(commit), Some(task)) => task
            .reports
            .iter()
            .any(|r| r.commit.as_ref() == Some(commit)),
        _ => false,
    };
    if !generated::review_commit_recordable(
        review.commit.is_some(),
        review.commit.is_some() && review.commit.as_ref() == want,
        named,
    ) {
        return Err("Review commit names a head that a later report replaced".into());
    }
    if !generated::block_names_finding(review.verdict == Verdict::Block, review.findings.is_empty())
    {
        return Err("A block must name at least one finding so that it can be settled".into());
    }
    let mut findings = HashSet::new();
    for finding in &review.findings {
        nonblank(&finding.id, "Finding identity")?;
        nonblank(&finding.description, "Finding")?;
        if !findings.insert(&finding.id) || !evidence(&finding.evidence) {
            return Err("Findings require distinct identities and source evidence".into());
        }
    }
    let entry = RecordedReview { id: request.key.clone(), proposal: proposal.id.clone(), recorder: request.actor.clone(), provenance: "Authenticated recorder of an external independent-context result; not model attestation".into(), recorded_at: at.into(), review: review.clone(), dispositions: vec![], disposition_history: vec![] };
    db.execute(
        "INSERT INTO workspace_reviews(id,proposal,context,document) VALUES (?1,?2,?3,?4)",
        params![
            request.key,
            proposal.id,
            review.context,
            serde_json::to_string(&entry)?
        ],
    )?;
    Ok(
        serde_json::json!({"review":request.key,"eligible":eligible(proposal,&entry,want),"ready":ready(db,proposal)?}),
    )
}
pub fn dispose(
    db: &Connection,
    request: &Request,
    review: &str,
    dispositions: &[Disposition],
    at: &str,
) -> Result<serde_json::Value> {
    let entry: RecordedReview = journal::store::load(
        db,
        "SELECT document FROM workspace_reviews WHERE id=?1",
        review,
    )?;
    if dispositions.is_empty() {
        return Err("Record at least one finding disposition".into());
    }
    let mut distinct = HashSet::new();
    for disposition in dispositions {
        nonblank(&disposition.reason, "Parent disposition rationale")?;
        if !entry
            .review
            .findings
            .iter()
            .any(|f| f.id == disposition.finding)
            || !distinct.insert(&disposition.finding)
        {
            return Err("Dispositions must identify distinct delivered findings".into());
        }
    }
    let record = DispositionRecord {
        id: request.key.clone(),
        review: review.into(),
        actor: request.actor.clone(),
        recorded_at: at.into(),
        dispositions: dispositions.to_vec(),
    };
    db.execute(
        "INSERT INTO workspace_dispositions(id,review,document) VALUES (?1,?2,?3)",
        params![request.key, review, serde_json::to_string(&record)?],
    )?;
    Ok(
        serde_json::json!({"disposition":request.key,"review":review,"ready":ready(db,&super::load(db,&entry.proposal)?)?}),
    )
}
