mod notice;
mod support;
use super::{
    Result, authority,
    generated::{self, Facts},
    store, threads,
    types::*,
    wiki,
};
use crate::{
    journal::{self, Command as JournalCommand, Request as JournalRequest, types::Task},
    storage,
};
pub(super) use notice::insert as insert_report_or_wait_notice;
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::path::Path;
pub(super) use support::{
    append_anchored, append_comment, append_notice, append_with_images, authority_text, event,
    nonblank, validate_consumer,
};
pub fn decision_authority(db: &Connection, request: &Request) -> Result<Option<Authority>> {
    let Some(capability) = generated::action_capability(request.command.action()) else {
        return Ok((request.actor == "commander").then_some(Authority::Commander));
    };
    authority::find(
        db,
        &request.actor,
        support::target_key(db, request)?.as_deref(),
        capability,
    )
}
pub fn execute(db: &Connection, root: &Path, request: &Request, at: &str) -> Result<Value> {
    if request.key.len() > 96 {
        return Err("Workspace request keys must be at most 96 bytes".into());
    }
    if !super::duty::generated::key_allowed(&request.actor, &request.key) {
        return Err(
            "Request keys beginning with duty- are reserved for each author's own occurrence posts"
                .into(),
        );
    }
    let target = support::target_key(db, request)?;
    let registered = |name: &str| store::load_session(db, name).is_ok();
    let session = generated::session_actor(&request.actor, registered(&request.actor));
    let commander = request.actor == "commander";
    let administrator = commander || request.actor == "administration";
    authority::acting(request, &registered)?;
    let assigned: Option<String> = if let Some(thread) = request.command.thread() {
        db.query_row(
            "SELECT session FROM workspace_threads WHERE id=?1",
            [thread],
            |row| row.get(0),
        )?
    } else {
        None
    };
    let has = |capability| -> Result<bool> {
        let found = authority::find(db, &request.actor, target.as_deref(), capability)?;
        Ok((commander || session) && found.is_some())
    };
    // Only a standing company work grant may pick up work held by the main role.
    // Explicit assignments, including one to the main person, remain private routes.
    let main_pickup = if matches!(request.command, Command::Take { .. }) {
        let main = super::lifecycle::main_session(db)?;
        let main_route: bool = if let Some(thread) = request.command.thread() {
            db.query_row(
                "SELECT route_role IS 'main' FROM workspace_threads WHERE id=?1",
                [thread],
                |row| row.get(0),
            )?
        } else {
            false
        };
        main_route
            && main.is_some()
            && assigned == main
            && assigned.as_deref() != Some(&request.actor)
            && authority::grants(db)?.iter().any(|g| {
                g.revoked_at.is_none()
                    && g.grant.session == request.actor
                    && matches!(g.grant.scope, Scope::Company)
                    && g.grant.capabilities.contains(&Capability::Work)
            })
    } else {
        false
    };
    let mut facts = Facts {
        authenticated: administrator || session,
        commander,
        administrator,
        session,
        participant: commander || session,
        create: has(Capability::Create)?,
        work: has(Capability::Work)?,
        manage: has(Capability::Manage)?,
        assess: has(Capability::Assess)?,
        publish: has(Capability::Publish)?,
        routed: assigned.as_deref().is_none_or(|id| id == request.actor) || main_pickup,
        ..Facts::default()
    };
    wiki::authority(db, request, &mut facts)?;
    super::lifecycle::authority(db, request, &mut facts)?;
    facts.lifecycle &= commander || session;
    super::conversation::authority(db, request, &mut facts)?;
    super::amendments::authority(db, request, &mut facts)?;
    super::promises::authority(db, request, &mut facts)?;
    if !generated::allowed(request.command.action(), &facts) {
        return Err("The authenticated actor lacks authority, routing or current evidence for this operation".into());
    }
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
    let dispatched = match &request.command {
        Command::AttestSource {
            source,
            content_digest,
            evidence,
        } => {
            if !journal::evidence(evidence) {
                return Err("Source attestation requires retained supporting evidence".into());
            }
            let event = journal::intent::bounded_event(db, root, source)?;
            let digest = storage::digest(&serde_json::to_vec(&event.content)?);
            if *content_digest != digest {
                return Err("Source content digest does not match the preserved event".into());
            }
            db.execute(
                "INSERT INTO workspace_source_observations(id,session,event,snapshot,content_digest,kind,actor,evidence,recorded_at) VALUES (?1,?2,?3,?4,?5,'human_attestation',?6,?7,?8)",
                params![request.key,source.session,source.event,source.snapshot,digest,request.actor,serde_json::to_string(evidence)?,at],
            )?;
            Ok(
                json!({"source":source,"content_digest":digest,"kind":"human_attestation","actor":request.actor,"recorded_at":at,"authority_effect":"none; source enforcement is not enabled"}),
            )
        }
        Command::Commission { .. } | Command::RevokeCommission { .. } | Command::Bind { .. } => {
            super::lifecycle::execute(db, root, request, at)
        }
        Command::Frame { .. }
        | Command::Question { .. }
        | Command::Answer { .. }
        | Command::RecognizeAnswer { .. }
        | Command::WithdrawQuestion { .. }
        | Command::Interpret { .. }
        | Command::Work { .. }
        | Command::Reconcile { .. } => super::conversation::execute(db, root, request, at),
        Command::Grant { .. } | Command::Revoke { .. } => authority::execute(db, root, request, at),
        Command::Propose { .. }
        | Command::Review { .. }
        | Command::Dispose { .. }
        | Command::Publish { .. }
        | Command::Dismiss { .. } => wiki::execute(db, request, at),
        Command::Register {
            session,
            engine,
            provider_session,
            label,
        } => authority::register(db, session, engine, provider_session, label, at),
        Command::Wip { .. } => super::wip::execute(db, request, at),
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
                store::load_session(db, session)?;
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
        Command::Discuss {
            target,
            follow_up,
            body,
            session,
            images,
            ..
        } => {
            threads::validate_target(db, target)?;
            wiki::check_follow_up(db, target, follow_up.as_deref())?;
            let thread = format!("{key}-thread");
            db.execute("INSERT INTO workspace_threads(id,target_key,target,revision,generation,session) VALUES (?1,?2,?3,1,1,?4)",params![thread,target.key(),serde_json::to_string(target)?,session])?;
            threads::initial_route(db, &thread, session.as_deref())?;
            append_with_images(
                db,
                request,
                &thread,
                body,
                images.as_deref().unwrap_or(&[]),
                at,
            )?;
            Ok(json!({"thread":thread}))
        }
        Command::Context {
            thread,
            revision,
            target,
            reason,
        } => threads::context(db, request, thread, *revision, target, reason, at),
        Command::Hold { .. } => threads::hold(db, request, at),
        Command::ReleaseTarget { .. }
        | Command::Release { .. }
        | Command::ReleaseClaim { .. }
        | Command::ReleaseObservation { .. } => {
            super::repositories::releases::execute(db, request, at)
        }
        Command::PlaceGoal { .. } => super::repositories::placement::place(db, request),
        Command::Repository {
            slug,
            remote,
            reason,
        } => super::repositories::register(db, request, slug, remote, reason, at),
        Command::Observe { .. } => super::readings::observe(db, request, at),
        Command::Retract { .. } => super::readings::retract(db, request, at),
        Command::EndReporter { .. } => super::readings::end_reporter(db, request, at),
        Command::Amend { .. } => super::amendments::execute(db, request, at),
        Command::Comment { .. } => super::promises::comment(db, request, at),
        Command::Partition { .. } => super::partition::execute(db, request, at),
        Command::Promise { .. }
        | Command::ResolvePromise { .. }
        | Command::RebindPromise { .. }
        | Command::MessageOutcome { .. } => super::promises::execute(db, request, at),
        Command::ResolveReply {
            thread,
            source,
            digest,
            reason,
        } => super::owed::resolve(db, request, thread, source, digest, reason),
        Command::Acknowledge {
            thread,
            comment,
            digest,
        } => {
            if !session {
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
        Command::Take { task, expected } => {
            super::worker::machines::retire::check_take(db, root, &request.actor)?;
            let claim = JournalCommand::Claim {
                task: task.clone(),
                expected: *expected,
            };
            let mut result = run("", claim)?;
            if assigned.is_none() || main_pickup {
                threads::route(db, task, Some(&request.actor))?;
            }
            super::verdict_delivery::deliver_verdict(db, request, task, at, &mut result)?;
            Ok(result)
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
            worker_limit: None,
            worker_idle: None,
            task,
            expected,
            sortie,
            reason,
            resume_when,
            uncertain,
            commit,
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
        Command::ReturnThread { .. } => threads::return_to_main(db, root, &request.command),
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
            if !generated::assign_wins(*generation, u64::try_from(current)?) {
                return Err("Assignment generation changed; read it again".into());
            }
            if let Target::Task { id } = threads::target(db, thread)? {
                let task: Task =
                    journal::store::load(db, "SELECT document FROM tasks WHERE id=?1", &id)?;
                if !generated::seat_assign_allowed(
                    seat_ready.unwrap_or(false),
                    task.state.phase == journal::generated::Phase::Ready,
                ) {
                    return Err("Automatic seat assignment requires a ready task".into());
                }
                match (resume_report, resume_trigger) {
                    (Some(report), Some(trigger)) => {
                        let repair = task.state.phase == journal::generated::Phase::Reported
                            && trigger == &super::worker::resume::repair_key(&id, report)
                            && task
                                .reports
                                .iter()
                                .any(|r| r.id == *report && r.commit.is_some());
                        if !(task.state.phase == journal::generated::Phase::Waiting || repair)
                            || task.latest_report.as_deref() != Some(report)
                            || !super::worker::resume::valid_trigger(db, &id, report, trigger)?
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
                        task: id,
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
            Ok(json!({"thread":thread,"session":session,"generation": u64::try_from(current)? + 1}))
        }
    };
    super::promises::mark_overdue(db, at)?;
    let skip = match &request.command {
        Command::Promise { .. } => Some(request.key.as_str()),
        Command::RebindPromise { promise, .. } => Some(promise.as_str()),
        _ => None,
    };
    super::promise_outcomes::close_matching_outcomes(db, at, skip)?;
    dispatched
}
