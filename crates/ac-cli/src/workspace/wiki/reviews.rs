use super::{Result, types::*};
use crate::{
    journal,
    workspace::{generated, operations::nonblank, types::Request},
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
fn blocking(entry: &RecordedReview) -> bool {
    (entry.review.verdict == Verdict::Block && entry.review.findings.is_empty())
        || entry.review.findings.iter().any(|f| {
            entry
                .dispositions
                .iter()
                .find(|d| d.finding == f.id)
                .is_none_or(|d| {
                    matches!(d.decision, Decision::ActBeforeShip | Decision::BundleAnyway)
                        && !evidence(&d.resolution)
                })
        })
}
fn eligible(proposal: &Proposal, entry: &RecordedReview) -> bool {
    let review = &entry.review;
    generated::review_eligible(
        proposal.digest == review.digest && proposal.basis.as_ref() == Some(&review.basis),
        !proposal.author_context.is_empty() && proposal.author_context != review.context,
        review.complete && evidence(&review.evidence),
        review.available && review.verdict != Verdict::Defer,
        review
            .findings
            .iter()
            .all(|f| entry.dispositions.iter().any(|d| d.finding == f.id)),
        blocking(entry),
    )
}
pub fn recorded(db: &Connection, proposal: &str) -> Result<Vec<RecordedReview>> {
    let mut entries: Vec<RecordedReview> = journal::store::query(
        db,
        "SELECT document FROM workspace_reviews WHERE proposal=?1 ORDER BY id",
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
pub fn ready(db: &Connection, proposal: &Proposal) -> Result<bool> {
    let Some(critique) = &proposal.critique else {
        return Ok(false);
    };
    selection(critique)?;
    let entries = recorded(db, &proposal.id)?;
    let blockers = entries.iter().any(blocking);
    let mut contexts = HashSet::new();
    let mut lenses = HashSet::new();
    let mut count = 0;
    for entry in entries {
        if eligible(proposal, &entry)
            && contexts.insert(entry.review.context)
            && lenses.insert(entry.review.lens.trim().to_lowercase())
        {
            count += 1;
        }
    }
    Ok(generated::review_ready(
        usize::from(critique.required),
        count,
        blockers,
    ))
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
        serde_json::json!({"review":request.key,"eligible":eligible(proposal,&entry),"ready":ready(db,proposal)?}),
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
