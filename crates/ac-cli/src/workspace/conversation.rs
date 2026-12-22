use super::board::generated::{self as board, Replacement};
use super::{Result, authority, generated::Facts, operations, threads, types::*, wiki};
use crate::journal::{self, Command as JournalCommand, Request as JournalRequest};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::path::Path;

mod questions;
mod recognition;
pub(crate) use questions::question_reuse;
pub(super) use questions::{latest_question, question, questions};

pub fn authority(db: &Connection, request: &Request, facts: &mut Facts) -> Result<()> {
    match &request.command {
        Command::Frame { thread, basis, .. }
        | Command::Question { thread, basis, .. }
        | Command::RecognizeAnswer { thread, basis, .. }
        | Command::Answer { thread, basis, .. }
        | Command::Interpret { thread, basis, .. }
        | Command::Work { thread, basis, .. } => {
            let now = threads::basis(db, thread)?;
            facts.basis = now.context_revision == basis.context_revision
                && now.task == basis.task
                && now.mission_revision == basis.mission_revision;
            facts.covered = now.coverage == basis.coverage;
            facts.previous = now.previous == basis.previous;
        }
        Command::Reconcile {
            thread,
            publication,
            ..
        } => {
            facts.proposal = db.query_row(
                "SELECT EXISTS(SELECT 1 FROM workspace_publications WHERE id=?1 AND thread=?2)",
                params![publication, thread],
                |r| r.get(0),
            )?;
        }
        _ => (),
    }
    if let Command::Answer {
        thread,
        question: id,
        basis,
        ..
    } = &request.command
    {
        let q = question(db, id, Some(&request.actor))?;
        facts.respondent = q.question.respondent == request.actor;
        let same_subject = threads::premise_eq(&threads::basis(db, thread)?, basis)
            && threads::subject_same(db, thread, basis)?;
        facts.basis = same_subject;
        facts.covered = same_subject;
        facts.previous = same_subject;
        facts.proposal = q.question.thread == *thread
            && q.current
            && threads::premise_eq(&q.question.response_basis, basis)
            && threads::subject_same(db, thread, basis)?;
    }
    if matches!(request.command, Command::RecognizeAnswer { .. }) {
        facts.proposal = recognition::proposal(db, request)?;
    }
    if let Command::WithdrawQuestion {
        thread,
        question: id,
        ..
    } = &request.command
    {
        let q = question(db, id, None)?;
        facts.proposal = board::can_withdraw(q.question.thread == *thread, q.state);
    }
    Ok(())
}

pub fn execute(
    db: &Connection,
    root: &Path,
    request: &Request,
    at: &str,
    issue_baseline: Option<Result<super::issue_watch::Baseline>>,
) -> Result<Value> {
    use operations::nonblank;
    let run = |command: JournalCommand| -> Result<journal::Receipt> {
        journal::store::apply_in(
            db,
            root,
            &JournalRequest {
                key: format!("ws-{}", request.key),
                actor: request.actor.clone(),
                command,
            },
        )
    };
    match &request.command {
        Command::Frame {
            thread,
            basis,
            title,
            summary,
            next,
            attention,
            links,
            evidence,
        } => {
            nonblank(title, "Conversation title")?;
            nonblank(summary, "Current interpretation")?;
            nonblank(next, "Next condition")?;
            if title.len() > 200 {
                return Err("Conversation title must be at most 200 bytes".into());
            }
            validate_links(db, links)?;
            for item in evidence {
                nonblank(&item.reference, "Evidence reference")?;
                nonblank(&item.observation, "Evidence observation")?;
            }
            let frame = Frame {
                id: request.key.clone(),
                thread: thread.clone(),
                actor: request.actor.clone(),
                basis: basis.clone(),
                title: title.clone(),
                summary: summary.clone(),
                next: next.clone(),
                attention: *attention,
                links: links.clone(),
                evidence: evidence.clone(),
                recorded_at: at.into(),
            };
            let doc = serde_json::to_value(frame)?;
            db.execute(
                "INSERT INTO workspace_frames(id,thread,document) VALUES(?1,?2,?3)",
                params![request.key, thread, doc.to_string()],
            )?;
            Ok(doc)
        }
        Command::Question {
            thread,
            basis,
            body,
            options,
            respondent,
            affects,
            supersedes,
            about,
            grounds,
            images,
            evidence_html,
            tailscale,
        } => {
            nonblank(body, "Question")?;
            operations::validate_consumer(db, respondent)?;
            if options.len() > 8 {
                return Err("Keep a question to at most eight alternatives; written answers are always available".into());
            }
            for option in options {
                nonblank(option, "Alternative")?;
            }
            validate_links(db, affects)?;
            let about = match about {
                Some(QuestionSubject::Issue(url)) => {
                    let reference = super::issue_watch::parse_issue_url(url)?;
                    Some(QuestionSubject::Issue(
                        super::issue_watch::canonical_issue_url(&reference),
                    ))
                }
                other => other.clone(),
            };
            match &about {
                Some(QuestionSubject::Wiki(id)) => {
                    wiki::published(db, id)?;
                }
                Some(QuestionSubject::Thread(id)) => {
                    threads::target(db, id)?;
                }
                Some(QuestionSubject::Issue(_)) | None => {}
            }
            let grounds_text = grounds.clone().unwrap_or_default();
            let image_ids = images.clone().unwrap_or_default();
            let evidence_text = evidence_html.clone().unwrap_or_default();
            if grounds_text.len() > 65536 {
                return Err("Question grounds must contain at most 65536 bytes".into());
            }
            if evidence_text.len() > 262144 {
                return Err("Question evidence page must contain at most 262144 bytes".into());
            }
            super::images::content(db, &image_ids)?;
            let last = latest_question(db, thread)?;
            let mut replaces = None;
            if let Some(id) = last {
                let existing = question(db, &id, None)?;
                let stored: Question = journal::store::load(
                    db,
                    "SELECT document FROM workspace_questions WHERE id=?1",
                    &id,
                )?;
                let same = stored.body == *body
                    && stored.respondent == *respondent
                    && stored.options == *options
                    && stored.affects == *affects
                    && stored.about == about
                    && stored.grounds == grounds_text
                    && stored.images == image_ids
                    && stored.evidence_html == evidence_text
                    && stored.tailscale == *tailscale;
                let replacement = board::replacement(
                    supersedes.is_some(),
                    supersedes.as_ref() == Some(&id),
                    same,
                    existing.state,
                );
                if super::landing::generated::displaces_commander(
                    replacement == Replacement::Replace,
                    stored.respondent == "commander",
                    respondent == "commander",
                ) {
                    return Err("Only a question for the commander can replace the commander's question in this conversation".into());
                }
                match replacement {
                    Replacement::Refuse => {
                        return Err(
                            "Replace only the last eligible question in this conversation".into(),
                        );
                    }
                    Replacement::Reuse => return Ok(serde_json::to_value(stored)?),
                    Replacement::Replace => replaces = Some(id),
                    Replacement::Fresh => (),
                }
            } else if supersedes.is_some() {
                return Err("This conversation has no question to replace".into());
            }
            operations::append_comment(db, request, thread, body, at)?;
            let mut q = Question::new(
                request.key.clone(),
                thread.clone(),
                request.actor.clone(),
                basis.clone(),
                threads::basis(db, thread)?,
                body.clone(),
                options.clone(),
                respondent.clone(),
                affects.clone(),
                replaces.clone(),
                at.into(),
            );
            q.about = about.clone();
            q.grounds = grounds_text;
            q.images = image_ids;
            q.evidence_html = evidence_text;
            q.tailscale = tailscale.clone();
            let doc = serde_json::to_value(q)?;
            db.execute("INSERT INTO workspace_questions(id,thread,supersedes,document) VALUES(?1,?2,?3,?4)",params![request.key,thread,replaces,doc.to_string()])?;
            if let Some(QuestionSubject::Issue(url)) = &about {
                let reference = super::issue_watch::parse_issue_url(url)?;
                let baseline = issue_baseline
                    .ok_or("The linked GitHub issue comment baseline was not read")?
                    .map_err(|error| format!("Cannot read linked GitHub issue to record its comment baseline: {error}"))?;
                if baseline.reference != reference {
                    return Err("Linked GitHub issue baseline does not match the question".into());
                }
                let stopped = baseline.stop_reason.as_ref().map(|_| at);
                let reason = baseline.stop_reason.as_deref();
                db.execute(
                    "INSERT INTO workspace_issue_watches(question,repository,number,baseline,stopped_at,stop_reason) VALUES (?1,?2,?3,?4,?5,?6)",
                    params![request.key, reference.repository, i64::try_from(reference.number)?, super::issue_watch::baseline_from_document(&baseline), stopped, reason],
                )?;
            }
            super::tailscale::record_plan(db, &request.key, tailscale.as_ref())?;
            Ok(doc)
        }
        Command::Answer {
            thread,
            question,
            body,
            images,
            ..
        } => {
            if let crate::workspace::types::Target::Task { id } = threads::target(db, thread)? {
                let task: crate::journal::types::Task =
                    journal::store::load(db, "SELECT document FROM tasks WHERE id=?1", &id)?;
                if task.state.phase == crate::journal::generated::Phase::Cancelled {
                    return Err("This question's work was cancelled".into());
                }
            }
            let current_question = self::question(db, question, Some(&request.actor))?;
            if !current_question.current {
                return Err("This question changed; open the conversation".into());
            }
            operations::append_with_images(
                db,
                request,
                thread,
                body,
                images.as_deref().unwrap_or(&[]),
                at,
            )?;
            db.execute(
                "INSERT INTO workspace_answers(id,question) VALUES(?1,?2)",
                params![request.key, question],
            )?;
            super::tailscale::record_choice(db, question)?;
            Ok(json!({"thread":thread,"question":question,"answer":request.key}))
        }
        Command::RecognizeAnswer { .. } => recognition::record(db, request, at),
        Command::WithdrawQuestion {
            thread,
            question: id,
            reason,
        } => {
            nonblank(reason, "Withdrawal reason")?;
            let withdrawal = Withdrawal {
                actor: request.actor.clone(),
                reason: reason.clone(),
                recorded_at: at.into(),
            };
            db.execute("UPDATE workspace_questions SET document=json_set(document,'$.withdrawal',json(?1)) WHERE id=?2",params![serde_json::to_string(&withdrawal)?,id])?;
            Ok(json!({"thread":thread,"question":id,"withdrawal":withdrawal}))
        }
        Command::Interpret {
            thread,
            basis,
            mission,
            mission_revision,
            title,
            intent,
            source,
            reason,
            repository,
        } => {
            if mission.is_none() {
                super::wip::require_room(db)?;
            }
            nonblank(reason, "Interpretation rationale")?;
            super::repositories::require(db, repository)?;
            journal::intent::preserved(db, root, source)?;
            let in_thread = source.session == "ac.workspace" && db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_comments WHERE id=?1 AND thread=?2 AND digest=?3) OR EXISTS(SELECT 1 FROM workspace_amendments a JOIN workspace_comments c ON c.id=a.comment WHERE a.id=?1 AND c.thread=?2 AND a.digest=?3)",params![source.event,thread,source.snapshot],|r|r.get::<_,bool>(0))?;
            let origin = operations::decision_authority(db, request)?
                .ok_or("Missing interpretation authority")?;
            if !in_thread && authority::source(db, &origin)?.as_ref() != Some(source) {
                return Err("Interpretation must retain a user source in this conversation or the original creation delegation".into());
            }
            let command = match (mission, mission_revision) {
                (None, None) => JournalCommand::Mission {
                    title: title.clone(),
                    intent: intent.clone(),
                    source: source.clone(),
                    repository: repository.clone(),
                },
                (Some(id), Some(revision)) => {
                    require_destination(db, &request.actor, id, Capability::Manage)?;
                    JournalCommand::ReviseMission {
                        mission: id.clone(),
                        expected_revision: *revision,
                        title: title.clone(),
                        intent: intent.clone(),
                        source: source.clone(),
                    }
                }
                _ => {
                    return Err(
                        "A mission correction requires both its identity and observed revision"
                            .into(),
                    );
                }
            };
            let receipt = run(command)?;
            let doc = json!({"id":request.key,"kind":"mission","thread":thread,"basis":basis,"object":receipt.object,"revision":receipt.mission_revision,"source":source,"reason":reason,"actor":request.actor,"recorded_at":at});
            record_interpretation(db, request, thread, &doc)?;
            Ok(doc)
        }
        Command::Work {
            thread,
            basis,
            mission,
            mission_revision,
            title,
            requirements,
            consumer,
            session,
            repository,
            in_reply_to,
        } => {
            require_destination(db, &request.actor, mission, Capability::Create)?;
            super::repositories::require(db, repository)?;
            operations::validate_consumer(db, consumer)?;
            if request.key.strip_prefix("next-").is_some_and(|digest| {
                digest.len() == 48 && digest.bytes().all(|byte| byte.is_ascii_hexdigit())
            }) {
                super::worker::next::open_once(db, mission, requirements)?;
            }
            let receipt = run(JournalCommand::Task {
                mission: mission.clone(),
                mission_revision: *mission_revision,
                title: title.clone(),
                requirements: requirements.clone(),
                consumer: consumer.clone(),
                authority: operations::authority_text(db, request)?,
                reference: Some(format!("ac:thread:{thread}")),
                repository: repository.clone(),
            })?;
            threads::initial_route(db, &receipt.object, session.as_deref())?;
            if super::perf::automatic(&receipt.object) {
                super::schedule::premortem::manual_pickup(db, &receipt.object, at)?;
            }
            let doc = json!({"id":request.key,"kind":"work","thread":thread,"basis":basis,"object":receipt.object,"mission":mission,"mission_revision":mission_revision,"actor":request.actor,"recorded_at":at});
            record_interpretation(db, request, thread, &doc)?;
            if let Some(source) = in_reply_to {
                super::promises::link_outcome(
                    db,
                    &request.key,
                    thread,
                    source,
                    "work",
                    &receipt.object,
                    None,
                )?;
            }
            Ok(doc)
        }
        Command::Reconcile {
            publication,
            reason,
            ..
        } => {
            nonblank(reason, "Reconciliation rationale")?;
            wiki::reconcile(db, root, publication)
        }
        Command::ConcludeGoal {
            mission,
            mission_revision,
            work_key,
            outcome,
            reason,
            evidence,
        } => {
            require_destination(db, &request.actor, mission, Capability::Manage)?;
            if matches!(outcome, crate::journal::GoalOutcome::Legacy) {
                return Err(
                    "Only achieved or stopped goal outcomes can be recorded; legacy is reserved for migrated goals."
                        .into(),
                );
            }
            nonblank(reason, "Goal outcome reason")?;
            let receipt = run(JournalCommand::ConcludeGoal {
                mission: mission.clone(),
                mission_revision: *mission_revision,
                work_key: work_key.clone(),
                outcome: *outcome,
                reason: reason.clone(),
                evidence: evidence.clone(),
            })?;
            Ok(json!({
                "mission": mission,
                "mission_revision": receipt.mission_revision,
                "work_key": work_key,
                "outcome": outcome,
                "reason": reason,
                "evidence": evidence,
                "actor": request.actor,
                "recorded_at": at
            }))
        }
        _ => Err("A conversation interpretation operation is required".into()),
    }
}

fn record_interpretation(
    db: &Connection,
    request: &Request,
    thread: &str,
    document: &Value,
) -> Result<()> {
    db.execute(
        "INSERT INTO workspace_interpretations(id,thread,document) VALUES(?1,?2,?3)",
        params![request.key, thread, document.to_string()],
    )?;
    Ok(())
}

fn require_destination(
    db: &Connection,
    actor: &str,
    mission: &str,
    capability: Capability,
) -> Result<()> {
    if authority::find(db, actor, Some(&format!("mission:{mission}")), capability)?.is_none() {
        return Err("The destination mission requires its own applicable authority".into());
    }
    Ok(())
}

pub(super) fn validate_links(db: &Connection, links: &[Target]) -> Result<()> {
    let mut identities = std::collections::BTreeSet::new();
    for target in links {
        threads::validate_target(db, target)?;
        if !identities.insert(target.key()) {
            return Err("Related responsibilities must have distinct stable identities".into());
        }
    }
    Ok(())
}
