mod notice;
mod take;
use super::{
    Result,
    authority::{self, authority_text, decision_authority},
    commands::{self, Opening, Settled},
    conversation, generated,
    messages::{append_comment, validate_consumer},
    session_list, threads,
    types::*,
};
use crate::journal::{self, Command as JournalCommand, Request as JournalRequest};
pub(super) use notice::insert as insert_report_or_wait_notice;
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::path::Path;

fn check_wake_notice(db: &Connection, command: &Command) -> Result<()> {
    let (thread, comment, handover) = match command {
        Command::Wake {
            thread, comment, ..
        }
        | Command::Work {
            thread,
            in_reply_to: Some(comment),
            wake_key: Some(_),
            ..
        } => (thread, comment, None),
        Command::Comment {
            thread,
            in_reply_to: Some(comment),
            wake_key: Some(key),
            ..
        } => (thread, comment, Some(key)),
        _ => return Ok(()),
    };
    if comment.starts_with("retro-")
        || !db.prepare(
            "SELECT 1 FROM workspace_comments c
             WHERE c.id=?1 AND c.thread=?2 AND c.actor='controller'
             AND NOT EXISTS(SELECT 1 FROM workspace_stand_in_wakes w
                 WHERE w.request_key=?3 AND w.thread=c.thread AND w.comment=c.id AND w.state='opened')",
        )?.exists(params![comment, thread, handover])?
    {
        return Ok(());
    }
    if comment.starts_with("premortem-") || comment.starts_with("assess-due-") {
        let every = threads::read(db, |_, _| Ok(()))?;
        if (super::landing::notice::notices().live)(db, &every)?.contains(comment) {
            return Ok(());
        }
    }
    Err("That controller notice is no longer active. Read the outstanding inputs again".into())
}

pub fn execute<'a>(db: &Connection, root: &Path, opening: Opening<'a>) -> Result<Settled<'a>> {
    let (request, at) = (opening.request, &opening.at.clone());
    let mut asked = commands::ask(db, opening)?;
    let assigned = asked.assigned.clone();
    let main_pickup = take::company_main_pickup(db, request, assigned.as_deref())?;
    let resume_pickup = take::resume_pickup(db, request, assigned.as_deref())?;
    let route_return = take::company_route_return(db, request, assigned.as_deref())?;
    asked.pickup(main_pickup, resume_pickup, route_return);
    let admitted = asked.admit(db)?;
    check_wake_notice(db, &request.command)?;
    let key = format!("ws-{}", request.key);
    let run = |suffix: &str, command: JournalCommand| -> Result<Value> {
        let request = JournalRequest {
            key: format!("{key}{suffix}"),
            actor: request.actor.clone(),
            command,
        };
        Ok(serde_json::to_value(super::lifecycle::record(
            db, root, &request,
        )?)?)
    };
    let above = || match &request.command {
        Command::Question { .. } => super::tailscale::ask(db, request, at),
        Command::Answer { question, .. } | Command::RecognizeAnswer { question, .. } => {
            let answered = conversation::execute(db, root, request, at)?;
            super::tailscale::record_choice(db, question)?;
            Ok(answered)
        }
        Command::Work {
            mission,
            requirements,
            ..
        } if commands::continues_goal(&request.key) => {
            super::worker::next::open_once(db, mission, requirements)?;
            conversation::execute(db, root, request, at)
        }
        Command::Revoke {
            grant,
            cancelled_peer: Some(name),
            ..
        } => {
            super::worker::machines::retire::check_recall(db, root, name, grant)?;
            authority::execute(db, root, request, at)
        }
        Command::Retro { .. } => super::retro::execute(db, request),
        Command::SeatLoop { .. } => super::worker::seat_settings::execute(db, request),
        Command::Open {
            title,
            body,
            requirements,
            session,
            consumer,
            repository,
        } => {
            super::wip::require_room(db)?;
            if let Some(session) = session {
                session_list::load_session(db, session)?;
            }
            super::repositories::require(db, repository)?;
            validate_consumer(db, consumer)?;
            nonblank(title, "Title")?;
            nonblank(requirements, "Requirements")?;
            let task = format!("{key}-task");
            let message = append_comment(db, request, &task, body, at)?;
            // A delegated author's message is not relabeled as a user message.
            let source = authority::source(
                db,
                &decision_authority(db, request)?.ok_or("Missing creation authority")?,
            )?
            .unwrap_or(message);
            run(
                "-mission",
                JournalCommand::Mission {
                    title: title.clone(),
                    intent: requirements.clone(),
                    source,
                    repository: repository.clone(),
                },
            )?;
            let result = run(
                "-task",
                JournalCommand::Task {
                    mission: format!("{key}-mission"),
                    mission_revision: 1,
                    title: title.clone(),
                    requirements: requirements.clone(),
                    consumer: consumer.clone(),
                    authority: authority_text(db, request)?,
                    reference: None,
                    repository: repository.clone(),
                },
            )?;
            threads::initial_route(db, &task, session.as_deref())?;
            Ok(result)
        }
        Command::Acknowledge {
            thread,
            comment,
            digest,
        } => {
            let registered = authority::registered(db, &request.actor);
            if !generated::session_actor(&request.actor, registered) {
                return Err("Only registered participants record delivery acknowledgements".into());
            }
            let exists: bool = db.query_row(
                "SELECT EXISTS(SELECT 1 FROM workspace_comments WHERE id=?1 AND thread=?2)",
                params![comment, thread],
                |row| row.get(0),
            )?;
            if !exists {
                return Err("Acknowledgement must identify a message in this conversation".into());
            }
            let read = super::amendments::version(db, comment, digest)?;
            let held = super::delivery::held(db, &request.actor, comment)?;
            let holds = i64::try_from(super::delivery::generated::acknowledged(held, read))?;
            db.execute("INSERT INTO workspace_acknowledgements(session,comment,recorded_at,amendment) VALUES (?1,?2,?3,?4) ON CONFLICT DO UPDATE SET amendment=excluded.amendment",params![request.actor,comment,at,holds])?;
            Ok(json!({"thread":thread,"comment":comment,"acknowledged_by":request.actor}))
        }
        Command::Take { .. } => {
            let reroute = assigned.is_none() || main_pickup;
            let resume = resume_pickup.is_some();
            take::take(db, root, request, take::Route { reroute, resume }, at, &run)
        }
        Command::Report {
            task,
            expected,
            sortie,
            summary,
            evidence,
            commit,
            gate,
        } => {
            super::delivery::check_report(db, task, &request.actor, sortie)?;
            take::hold_report(db, task)?;
            let stored = match gate {
                Some(g) if g.observation.trim().is_empty() => {
                    return Err(format!(
                        "Report gate needs a nonblank observation, for example {}",
                        crate::journal::types::GATE_SHAPE
                    )
                    .into());
                }
                Some(_) => gate.clone(),
                None => Some(crate::journal::Gate {
                    status: crate::journal::GateStatus::NotRun,
                    observation: "gate result not supplied; execution unknown".into(),
                }),
            };
            let result = run(
                "",
                JournalCommand::Report {
                    task: task.clone(),
                    expected: *expected,
                    sortie: sortie.clone(),
                    summary: summary.clone(),
                    evidence: evidence.clone(),
                    commit: commit.clone(),
                },
            )?;
            let g = stored.unwrap();
            let status = match g.status {
                crate::journal::GateStatus::Pass => "pass",
                crate::journal::GateStatus::Fail => "fail",
                crate::journal::GateStatus::NotRun => "not_run",
            };
            db.execute(
                "INSERT INTO workspace_report_gates(report,status,observation,recorded_at) VALUES (?1,?2,?3,?4)",
                params![format!("ws-{}", request.key), status, g.observation, at],
            )?;
            Ok(result)
        }
        Command::Wait {
            worker_limit: Some(_),
            ..
        }
        | Command::Wait {
            worker_idle: Some(_),
            ..
        } => notice::observation(db, request, assigned.as_deref(), at),
        Command::Wait {
            task,
            expected,
            sortie,
            reason,
            resume_when,
            uncertain,
            commit,
            after,
            ..
        } => run(
            "",
            JournalCommand::Wait {
                task: task.clone(),
                expected: *expected,
                sortie: sortie.clone(),
                reason: reason.clone(),
                resume_when: resume_when.clone(),
                uncertain: *uncertain,
                commit: commit.clone(),
                after: after.clone(),
            },
        ),
        Command::Assess {
            task,
            expected,
            report,
            verdict,
            summary,
            evidence,
        } => run(
            "",
            JournalCommand::Assess {
                task: task.clone(),
                expected: *expected,
                report: report.clone(),
                verdict: *verdict,
                summary: summary.clone(),
                evidence: evidence.clone(),
            },
        ),
        Command::Cancel {
            task,
            expected,
            reason,
        } => run(
            "",
            JournalCommand::Cancel {
                task: task.clone(),
                expected: *expected,
                reason: reason.clone(),
            },
        ),
        Command::Revise {
            task,
            expected,
            title,
            requirements,
            consumer,
            reason,
        } => {
            validate_consumer(db, consumer)?;
            run(
                "",
                JournalCommand::Revise {
                    task: task.clone(),
                    expected: *expected,
                    title: title.clone(),
                    requirements: requirements.clone(),
                    consumer: consumer.clone(),
                    authority: authority_text(db, request)?,
                    reason: reason.clone(),
                },
            )
        }
        Command::ReturnThread {
            thread,
            session,
            peer_recall: Some(true),
            ..
        } => {
            super::worker::machines::retire::check_return(db, root, session, thread)?;
            threads::return_to_main(db, request)
        }
        Command::Assign {
            thread,
            generation,
            expected,
            session,
            reason,
            resume_report,
            resume_trigger,
            seat_ready,
        } => {
            nonblank(reason, "Assignment rationale")?;
            let current: i64 = db.query_row(
                "SELECT generation FROM workspace_threads WHERE id=?1",
                [thread],
                |row| row.get(0),
            )?;
            let current = u64::try_from(current)?;
            if !generated::assign_wins(*generation, current) {
                return Err("Assignment generation changed; read it again".into());
            }
            if let (Some(true), Some(report), None) = (seat_ready, resume_report, resume_trigger) {
                if *generation != current {
                    return Err("The recovery route changed; read it again".into());
                }
                let worker = session.as_deref().ok_or("A recovery needs a worker")?;
                take::assign_recovery(db, thread, worker, *expected, report)?;
                take::check_pickup(db, thread)?;
            } else if let Some(task) = threads::subject_task(db, thread)? {
                if !generated::seat_assign_allowed(
                    seat_ready.unwrap_or(false),
                    task.state.phase == journal::generated::Phase::Ready,
                ) {
                    return Err("Automatic seat assignment requires a ready task".into());
                }
                match (resume_report, resume_trigger) {
                    (Some(report), Some(trigger)) => {
                        let repair = task.state.phase == journal::generated::Phase::Reported
                            && trigger == &super::worker::resume::repair_key(&task.id, report)
                            && task
                                .reports
                                .iter()
                                .any(|r| r.id == *report && r.commit.is_some());
                        let waiting = task.state.phase == journal::generated::Phase::Waiting
                            && journal::prerequisites::message_continues_now(db, &task)?;
                        if !(waiting || repair)
                            || task.latest_report.as_deref() != Some(report)
                            || !super::worker::resume::valid_trigger(db, &task.id, report, trigger)?
                        {
                            return Err(
                                "Waiting report or restart trigger changed; read it again".into()
                            );
                        }
                    }
                    (None, None) => (),
                    _ => {
                        return Err(
                            "Restart assignment requires both its waiting report and trigger"
                                .into(),
                        );
                    }
                }
                let revision = task.requirements();
                run(
                    "",
                    JournalCommand::Revise {
                        task: task.id.clone(),
                        expected: expected.ok_or("Task assignment requires its journal basis")?,
                        title: revision.title.clone(),
                        requirements: revision.requirements.clone(),
                        consumer: revision.consumer.clone(),
                        authority: authority_text(db, request)?,
                        reason: reason.clone(),
                    },
                )?;
            } else if expected.is_some() || resume_report.is_some() || resume_trigger.is_some() {
                return Err("A non-task conversation has no task basis".into());
            }
            threads::route(db, thread, session.as_deref())?;
            if resume_trigger.is_some() {
                threads::initial_route(db, thread, session.as_deref())?;
            }
            Ok(json!({"thread":thread,"session":session,"generation":current + 1}))
        }
        _ => commands::needs_above(),
    };
    admitted.run(db, root, above)
}
