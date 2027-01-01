use super::{
    Result,
    generated::{self, Action, Facts, State},
    prerequisites,
    types::*,
};

fn returned_count(task: &Task, revision: u64) -> u64 {
    let after = task
        .reports
        .iter()
        .rposition(|r| r.outcome == Outcome::Delivered && r.basis.revision == revision)
        .map_or(0, |at| at + 1);
    task.reports[after..]
        .iter()
        .filter(|r| r.outcome == Outcome::Returned && r.basis.revision == revision)
        .count() as u64
}

pub fn text(value: &str, field: &str) -> Result<()> {
    if value.trim().is_empty() {
        return Err(format!("{field} must contain nonblank text").into());
    }
    Ok(())
}

pub fn evidence(items: &[Evidence]) -> bool {
    !items.is_empty()
        && items
            .iter()
            .all(|item| !item.reference.trim().is_empty() && !item.observation.trim().is_empty())
}

pub fn numbered_condition(line: &str) -> Option<&str> {
    let (number, text) = line.trim_start().split_once(". ")?;
    (!number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())).then(|| text.trim())
}

fn counterexample(line: &str) -> Option<&str> {
    line.trim().strip_prefix("Counterexample:").map(str::trim)
}

fn named(wrong: &str) -> bool {
    !matches!(wrong, "" | "<wrong outcome>")
}

pub(super) fn required_counterexamples(requirements: &str) -> Result<Vec<String>> {
    text(requirements, "Requirements")?;
    requirements.lines().filter_map(numbered_condition).filter_map(counterexample)
        .map(|wrong| {
            if !named(wrong) {
                return Err("Revise requirements to name a concrete wrong outcome on the same numbered line as 'Counterexample:'.".into());
            }
            Ok(wrong.to_owned())
        }).collect()
}

fn disproof(item: &Evidence) -> Option<String> {
    let mut lines = item.observation.trim().lines();
    let wrong = counterexample(lines.next()?)?;
    let how = lines.next()?.trim().strip_prefix("Ruled out by ")?;
    if !named(wrong) || matches!(how.trim(), "" | "<observed result>") {
        return None;
    }
    Some(wrong.to_owned())
}

fn checkpoint(commit: &Option<String>) -> Result<()> {
    if let Some(commit) = commit
        && !((commit.len() == 40 || commit.len() == 64)
            && commit
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
    {
        return Err("Commit must be a full lowercase Git object ID".into());
    }
    Ok(())
}

#[derive(Default)]
pub struct Related {
    pub released: bool,
    pub unheld: bool,
    pub after: Vec<Prerequisite>,
    pub question: Option<String>,
}

pub fn change(
    task: &mut Task,
    mission: &Mission,
    request: &Request,
    judges: Option<bool>,
    related: Related,
    at: &str,
) -> Result<()> {
    let (action, expected) = match &request.command {
        Command::Claim { expected, .. } if task.state.phase == generated::Phase::Waiting => {
            (Action::Resume, expected)
        }
        Command::Claim { expected, .. } => (Action::Claim, expected),
        Command::Report { expected, .. } => (Action::Report, expected),
        Command::Wait {
            expected,
            uncertain,
            commit,
            ..
        } => {
            let reported = task.state.phase == generated::Phase::Reported;
            let recorded = !related.after.is_empty()
                || commit.is_some()
                || (!reported && task.saved_commit().is_some())
                || related.question.is_some()
                || prerequisites::holds(task).next().is_some()
                || {
                    let after = task
                        .reports
                        .iter()
                        .rposition(|r| r.outcome == Outcome::Delivered && r.basis == *expected)
                        .map_or(0, |at| at + 1);
                    task.reports[after..]
                        .iter()
                        .any(|r| r.outcome == Outcome::Uncertain && r.basis == *expected)
                };
            let handbacks = returned_count(task, expected.revision);
            let action = generated::wait_action(reported, recorded, *uncertain, handbacks);
            if reported && action == Action::Handback {
                return Err("A reported task needs a recorded counterpart or uncertain wait; its delivered report stays".into());
            }
            (action, expected)
        }
        Command::Assess {
            expected, verdict, ..
        } => (
            if *verdict == Verdict::Accept {
                Action::Accept
            } else {
                Action::Reject
            },
            expected,
        ),
        Command::Cancel { expected, .. } => (Action::Cancel, expected),
        Command::Revise { expected, .. } => (Action::Revise, expected),
        _ => return Err("A task mutation is required".into()),
    };
    let sortie = match &request.command {
        Command::Report { sortie, .. } | Command::Wait { sortie, .. } => Some(sortie.as_str()),
        _ => None,
    };
    let report = match &request.command {
        Command::Assess { report, .. } => task.reports.iter().find(|r| &r.id == report),
        _ => None,
    };
    let has_evidence = match &request.command {
        Command::Report {
            evidence: items, ..
        }
        | Command::Assess {
            evidence: items, ..
        } => evidence(items),
        _ => false,
    };
    let facts = Facts {
        mission: expected.mission_revision == mission.current().revision
            && task.requirements().mission_revision == mission.current().revision,
        owner: task.sorties.iter().any(|s| {
            Some(s.id.as_str()) == task.current_sortie.as_deref()
                && Some(s.id.as_str()) == sortie
                && s.owner == request.actor
                && s.basis == *expected
        }),
        consumer: judges.unwrap_or(task.requirements().consumer == request.actor),
        report: report.is_some_and(|r| {
            Some(&r.id) == task.latest_report.as_ref()
                && Some(&r.sortie) == task.current_sortie.as_ref()
                && r.outcome == Outcome::Delivered
                && r.basis == *expected
        }),
        evidence: has_evidence,
        released: related.released,
        unheld: related.unheld,
        other: task.state.phase != generated::Phase::Ready
            || !task.reports.last().is_some_and(|r| {
                r.outcome == Outcome::Returned
                    && r.basis.revision == task.state.revision
                    && r.actor == request.actor
            }),
        counterexample: match &request.command {
            Command::Assess {
                verdict: Verdict::Accept,
                evidence,
                ..
            } => generated::counterexamples_covered(
                &required_counterexamples(&task.requirements().requirements)?,
                &evidence.iter().filter_map(disproof).collect::<Vec<_>>(),
            ),
            _ => false,
        },
    };
    let transition = transition(
        task.state,
        action,
        expected.revision,
        expected.generation,
        facts,
    )?;
    match &request.command {
        Command::Claim { .. } => {
            task.current_sortie = Some(request.key.clone());
            task.sorties.push(Sortie {
                id: request.key.clone(),
                owner: request.actor.clone(),
                basis: Expected {
                    generation: transition.state.generation,
                    ..*expected
                },
                recorded_at: at.into(),
            });
        }
        Command::Report {
            sortie,
            summary,
            evidence,
            commit,
            ..
        } => {
            text(summary, "Report summary")?;
            checkpoint(commit)?;
            task.reports.push(Report {
                id: request.key.clone(),
                sortie: sortie.clone(),
                basis: *expected,
                actor: request.actor.clone(),
                outcome: Outcome::Delivered,
                summary: summary.clone(),
                resume_when: None,
                evidence: evidence.clone(),
                commit: commit.clone(),
                gate: None,
                after: Vec::new(),
                question: None,
                recorded_at: at.into(),
            });
            task.latest_report = Some(request.key.clone());
        }
        Command::Wait {
            sortie,
            reason,
            resume_when,
            uncertain,
            commit,
            ..
        } => {
            text(reason, "Waiting reason")?;
            text(resume_when, "Observable resumption condition")?;
            checkpoint(commit)?;
            let handback = action == Action::Handback;
            task.reports.push(Report {
                id: request.key.clone(),
                sortie: sortie.clone(),
                basis: *expected,
                actor: request.actor.clone(),
                outcome: if handback {
                    Outcome::Returned
                } else if *uncertain {
                    Outcome::Uncertain
                } else {
                    Outcome::Waiting
                },
                summary: reason.clone(),
                resume_when: Some(resume_when.clone()),
                evidence: vec![],
                commit: commit.clone(),
                gate: None,
                after: if handback { Vec::new() } else { related.after },
                question: if handback || *uncertain {
                    None
                } else {
                    related.question
                },
                recorded_at: at.into(),
            });
            task.latest_report = Some(request.key.clone());
        }
        Command::Assess {
            report,
            verdict,
            summary,
            evidence,
            ..
        } => {
            text(summary, "Consumer assessment")?;
            task.assessments.push(Assessment {
                id: request.key.clone(),
                report: report.clone(),
                basis: *expected,
                consumer: request.actor.clone(),
                verdict: *verdict,
                summary: summary.clone(),
                evidence: evidence.clone(),
                recorded_at: at.into(),
            });
        }
        Command::Cancel { reason, .. } => text(reason, "Cancellation reason")?,
        Command::Revise {
            title,
            requirements,
            consumer,
            authority,
            reason,
            ..
        } => {
            required_counterexamples(requirements)?;
            for (value, field) in [
                (title, "Title"),
                (consumer, "Consumer"),
                (authority, "Authority"),
                (reason, "Revision reason"),
            ] {
                text(value, field)?;
            }
            task.revisions.push(TaskRevision {
                revision: transition.state.revision,
                mission_revision: expected.mission_revision,
                title: title.clone(),
                requirements: requirements.clone(),
                consumer: consumer.clone(),
                authority: authority.clone(),
                reason: reason.clone(),
                actor: request.actor.clone(),
                recorded_at: at.into(),
            });
        }
        _ => unreachable!(),
    }
    task.state = transition.state;
    if transition.clear_owner {
        task.current_sortie = None;
        task.latest_report = None;
    }
    Ok(())
}

struct Transition {
    state: State,
    clear_owner: bool,
}

fn transition(
    state: State,
    action: Action,
    revision: u64,
    generation: u64,
    facts: Facts,
) -> Result<Transition> {
    let matching = generated::tokens_match(&state, revision, generation);
    let missing = generated::first_missing(action, &facts);
    if let Some(refused) = generated::refusal(&state, action, matching, missing) {
        return Err(generated::refusal_message(refused, action).into());
    }
    Ok(Transition {
        state: generated::advance(&state, action).ok_or("The task has no next state.")?,
        clear_owner: generated::action_rule(action).clear_owner,
    })
}

pub fn adopt_mission_revision(task: &mut Task, revision: u64, actor: &str, at: &str) -> Result<()> {
    let next = transition(
        task.state,
        Action::Revise,
        task.state.revision,
        task.state.generation,
        Facts {
            mission: true,
            ..Facts::default()
        },
    )?;
    let mut requirements = task.requirements().clone();
    requirements.revision = next.state.revision;
    requirements.mission_revision = revision;
    requirements.reason = "Mission intent changed; reassess work against the new intent.".into();
    requirements.actor = actor.into();
    requirements.recorded_at = at.into();
    task.revisions.push(requirements);
    task.state = next.state;
    task.current_sortie = None;
    task.latest_report = None;
    Ok(())
}

pub fn oid(s: &str) -> bool {
    matches!(s.len(), 40 | 64)
        && s.bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}
