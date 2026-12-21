//! One durable sample per due run. A notice key belongs to a journal event across
//! samples, including temporary holds and changes of main.
use super::{Result, generated};
use crate::journal::{generated::Phase, prerequisites};
use crate::workspace::{
    board, conversation, duty, landing, repositories, retro, task_time, threads,
    types::{QuestionView, Thread},
    worker::outcome::Episode,
};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::path::Path;

pub(super) const DEVICE: &str = "goal-premortem";

pub(super) fn latest(db: &Connection) -> Result<Option<Value>> {
    let result: Option<String> = db.query_row(
        "SELECT result FROM workspace_schedule_runs WHERE device=?1 AND finished_at IS NOT NULL ORDER BY due_at DESC LIMIT 1",
        [DEVICE], |r|r.get(0)).optional()?.flatten();
    // Older generic timer runs carried only a status word.
    Ok(result
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .filter(|v| v["goals"].is_object()))
}

fn pickup(task: &str, revision: u64, generation: u64) -> String {
    let basis = json!([task, revision, generation]);
    format!(
        "ready-{}",
        crate::storage::digest(basis.to_string().as_bytes())
    )
}

// The seat deliberately skips installation incidents. Use the scheduled pickup
// identity now, so the next sample observes the same notice even after a restart.
pub(in crate::workspace) fn manual_pickup(db: &Connection, task: &str, at: &str) -> Result<()> {
    let basis = threads::basis(db, task)?
        .task
        .ok_or("Missing pickup basis")?
        .expected;
    let key = format!(
        "premortem-{}",
        pickup(task, basis.revision, basis.generation)
    );
    if db
        .prepare("SELECT 1 FROM workspace_comments WHERE id=?1")?
        .exists([&key])?
    {
        return Ok(());
    }
    let body = format!(
        "Main must take or delegate {task}. Automatic pickup is disabled for installation incidents. Check current measurements before judging recovery."
    );
    retro::post(db, &key, task, &body, at)
}

/// A released wait's own check: one per wait report, so a replaced wait is a new event.
fn resume(wait: &str) -> String {
    format!("resume-{}", crate::storage::digest(wait.as_bytes()))
}

/// When a released wait became takeable: the later of the wait and its prerequisites' latest
/// acceptance, so time it was legitimately blocked is not charged as pickup delay.
fn release_since<'a>(
    wait: &'a crate::journal::types::Report,
    tasks: &'a [crate::journal::types::Task],
) -> &'a str {
    wait.after
        .iter()
        .filter_map(|p| tasks.iter().find(|t| t.id == p.task))
        .filter_map(|t| t.assessments.last().map(|a| a.recorded_at.as_str()))
        .fold(wait.recorded_at.as_str(), |latest, at| {
            if task_time::timestamp(at) > task_time::timestamp(latest) {
                at
            } else {
                latest
            }
        })
}

/// Whether a waiting task is released now, read from the store in the caller's transaction.
fn released_now(db: &Connection, task: &crate::journal::types::Task) -> Result<bool> {
    let mut current = std::collections::HashMap::new();
    if let Some(wait) = prerequisites::current_wait(task) {
        for p in &wait.after {
            let found: Option<(String, i64)> = db
                .query_row(
                    "SELECT json_extract(document,'$.state.phase'),json_extract(document,'$.state.revision') FROM tasks WHERE id=?1",
                    [&p.task],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let state = match found {
                Some((phase, revision)) => Some((
                    serde_json::from_value::<Phase>(json!(phase))?,
                    u64::try_from(revision)?,
                )),
                None => None,
            };
            current.insert(p.task.clone(), state);
        }
    }
    Ok(prerequisites::released(task, |id| {
        current.get(id).copied().flatten()
    }))
}

fn pickup_since(task: &crate::journal::types::Task) -> &str {
    task.assessments
        .last()
        .filter(|a| {
            generated::dates_pickup(
                a.verdict == crate::journal::Verdict::Reject,
                a.basis.revision == task.state.revision,
                a.basis.generation == task.state.generation,
            )
        })
        .map_or(&task.requirements().recorded_at, |a| &a.recorded_at)
}

fn pickup_age(since: &str, observed: &str) -> Option<u64> {
    // Subtract before truncating so a fractional second cannot trigger an early notice.
    let elapsed = task_time::timestamp(observed)? - task_time::timestamp(since)?;
    elapsed.whole_seconds().try_into().ok()
}

#[test]
fn pickup_age_counts_only_complete_seconds() {
    let since = "2026-01-01T00:00:00.501Z";
    assert_eq!(pickup_age(since, "2026-01-01T03:00:00.500Z"), Some(10799));
    assert_eq!(pickup_age(since, "2026-01-01T03:00:00.501Z"), Some(10800));
}

fn pause<C>(
    db: &Connection,
    threads: &[Thread<C>],
    questions: &[QuestionView],
    task: &str,
    report: &str,
    pickup: bool,
) -> Result<Option<Value>> {
    // The pool's thread hold on ready work (`idle_offer`) pauses its pickup check alike.
    if pickup && threads::task_held(threads, task) {
        let (reason, by) = threads::hold_detail(db, task)?.unwrap_or_default();
        return Ok(Some(json!({"hold":reason,"by":by})));
    }
    board::recorded_wait(db, questions, task, report)
}

pub(super) fn sample(db: &Connection, root: &Path, now: u64) -> Result<(String, String)> {
    let journal = crate::workspace::store::read_journal(db, root)?;
    let threads = threads::all(db)?;
    let questions = conversation::questions(db, &threads, None)?;
    let mains = crate::workspace::lifecycle::Mains::read(db)?;
    let mut goals = board::goals(
        &journal,
        &threads,
        &questions,
        repositories::placement::current(db)?,
        crate::workspace::worker::holdings::starts(root, &journal),
        &mains,
    );
    let mut hints = json!({});
    let records = journal.tasks.iter().map(|t| (t.id.as_str(), t)).collect();
    let installed = crate::workspace::perf::installed_rev(root);
    board::queue_steps(
        db,
        installed.as_deref(),
        &records,
        &mut goals,
        Some(&mut hints),
    )?;
    let main = duty::ensure_main_conversation(db)?;
    let prior = latest(db)?.unwrap_or_default();
    let mut sample = json!({"at":journal.observed_at,"previous_at":prior["at"],"goals":{},"reports":{},"checks":{},"departures":{}});
    let mut risks = 0;
    for mut goal in goals {
        let id = &goal.mission;
        let before = &prior["goals"][id]["accepted"];
        if !generated::include_goal(goal.closed, prior["goals"][id]["closed"] == false) {
            continue;
        }
        let tasks = journal.tasks.iter().filter(|t| t.mission == *id);
        let accepted = tasks
            .clone()
            .filter(|t| t.state.phase == Phase::Accepted)
            .filter_map(|t| t.assessments.last().map(|a| (&t.id, a)))
            .max_by_key(|(_, a)| &a.recorded_at)
            .map(|(task, a)| json!({"task":task,"report":a.report,"assessment":a.id,"at":a.recorded_at}));
        let mission = journal
            .missions
            .iter()
            .find(|m| m.id == *id)
            .ok_or("Missing goal")?
            .current();
        let previous = &prior["goals"][id];
        let mut open = json!({});
        for task in tasks.filter(|t| !board::generated::finished(t.state.phase)) {
            let route = threads.iter().find(|t| t.id == task.id);
            let owner = task
                .sorties
                .iter()
                .find(|s| Some(&s.id) == task.current_sortie.as_ref());
            let work = goal
                .work
                .iter_mut()
                .find(|w| w.task == task.id)
                .ok_or("Missing goal work")?;
            let report_pause = if work.phase == Phase::Reported {
                pause(
                    db,
                    &threads,
                    &questions,
                    &task.id,
                    task.latest_report.as_deref().ok_or("Missing report")?,
                    false,
                )?
            } else {
                None
            };
            work.apply_hold(report_pause.is_some());
            open[&task.id] = json!({
                "phase":work.phase,"standing":work.standing,"step":work.step(),"revision":task.state.revision,
                "generation":task.state.generation,
                "session":route.and_then(|t|t.session.as_ref()),"owner":owner.map(|s|&s.owner),
                "sortie":task.current_sortie,"judge":work.judge,"report":task.latest_report
            });

            // A rejection can return a new generation to the same revision.
            let wait = prerequisites::current_wait(task).filter(|_| {
                prerequisites::released(task, |id| {
                    journal
                        .tasks
                        .iter()
                        .find(|t| t.id == id)
                        .map(|t| (t.state.phase, t.state.revision))
                })
            });
            let ready = task.state.phase == Phase::Ready || wait.is_some();
            let pickup_id;
            let (bucket, event, since, report) = match task.state.phase {
                Phase::Waiting => {
                    let Some(wait) = wait else { continue };
                    pickup_id = resume(&wait.id);
                    let old = &previous["open"][&task.id];
                    if !generated::same_observation(
                        old["phase"] == open[&task.id]["phase"],
                        old["report"] == open[&task.id]["report"],
                    ) {
                        continue;
                    }
                    if prior["at"].as_str().is_none() {
                        continue;
                    }
                    (
                        "checks",
                        pickup_id.as_str(),
                        release_since(wait, &journal.tasks),
                        "",
                    )
                }
                Phase::Reported => {
                    let r = task.reports.last().ok_or("Reported task lacks a report")?;
                    (
                        "reports",
                        r.id.as_str(),
                        r.recorded_at.as_str(),
                        r.id.as_str(),
                    )
                }
                Phase::Running | Phase::Ready => {
                    let old = &previous["open"][&task.id];
                    let (event, same) = if ready {
                        pickup_id = pickup(&task.id, task.state.revision, task.state.generation);
                        (
                            pickup_id.as_str(),
                            old["revision"] == task.state.revision
                                && old["generation"] == task.state.generation,
                        )
                    } else {
                        let Some(sortie) = task.current_sortie.as_deref() else {
                            continue;
                        };
                        (sortie, old["sortie"] == sortie)
                    };
                    if !generated::same_observation(old["phase"] == open[&task.id]["phase"], same) {
                        continue;
                    }
                    let Some(at) = prior["at"].as_str() else {
                        continue;
                    };
                    let since = if ready {
                        pickup_since(task)
                    } else {
                        prior["checks"][event]["since"].as_str().unwrap_or(at)
                    };
                    ("checks", event, since, "")
                }
                _ => continue,
            };
            let key = format!("premortem-{event}");
            let author: Option<String> = db
                .query_row(
                    "SELECT actor FROM workspace_comments WHERE id=?1",
                    [&key],
                    |r| r.get(0),
                )
                .optional()?;
            // Don't spend the per-take fallback on a worker already reporting this pause.
            let idle = if task.state.phase == Phase::Running {
                Episode::current(db, &task.id, event)?
            } else {
                None
            };
            let told = author.as_deref() == Some("controller") || idle.is_some();
            let paused = if report.is_empty() {
                pause(db, &threads, &questions, &task.id, report, ready)?
            } else {
                report_pause
            };
            let age = if ready {
                pickup_age(since, &journal.observed_at)
            } else {
                task_time::seconds(since)
                    .and_then(|at| u64::try_from(at).ok())
                    .and_then(|at| now.checked_sub(at))
            };
            let mut state = generated::risk(
                age.unwrap_or_default(),
                paused.is_some(),
                told,
                main.is_some() && author.is_none(),
            );
            let judge = &work.judge;
            let queue = &hints[report];
            let step = work.step().unwrap_or_default();
            let mut action = generated::follow_up(
                paused.is_some(),
                ready,
                task.state.phase == Phase::Running,
                step,
            );
            if paused.as_ref().is_some_and(|v| v["state"] == "stale") {
                action = "Main to revisit the question against the revised request".into();
            }
            if paused.is_none()
                && let (Some(head), Some(base)) = (queue["head"].as_str(), queue["base"].as_str())
            {
                action.push_str(&format!(" (saved head {:.8}, base {:.8})", head, base));
            }
            if state == "notify"
                && let Some(thread) = &main
            {
                let previous = before
                    .as_u64()
                    .map_or_else(|| "unknown".into(), |n| n.to_string());
                let observation = if wait.is_some() {
                    format!(
                        "is released by its accepted prerequisites without a take since {since}"
                    )
                } else if let Some(start) = work.start.as_ref().filter(|_| ready) {
                    format!(
                        "is ready but held by an earlier start ({}), ready since {since}",
                        start.grounds
                    )
                } else if ready {
                    format!("has been ready without a take since {since}")
                } else if report.is_empty() {
                    format!(
                        "sortie {event} owned by {} still running without a report since the {since} sample",
                        open[&task.id]["owner"].as_str().unwrap_or("unknown")
                    )
                } else {
                    format!("report {event} since {since}, judge {judge}")
                };
                let body = format!(
                    "Goal premortem {id} · accepted {previous} → {}. Task {} {observation}. Check the current goal board for the next action before intervening.",
                    goal.met, task.id
                );
                retro::post(db, &key, thread, &body, &journal.observed_at)?;
                state = "outstanding".into();
            }
            if matches!(state.as_str(), "outstanding" | "awaiting route") {
                risks += 1;
            }
            let response: Option<String> = db
                .query_row(
                    "SELECT id FROM workspace_comments WHERE thread=?1 AND recorded_at>=?2
                 AND json_extract(source,'$.record.main')=1 ORDER BY sequence DESC LIMIT 1",
                    params![task.id, since],
                    |r| r.get(0),
                )
                .optional()?;
            sample[bucket][event] = json!({
                "pickup":ready, "resumable":wait.map(|w| &w.id),
                "goal":id, "task":task.id, "judge":judge, "since":since,
                "age_seconds":age, "state":state, "pause":paused,
                "notice":idle.or_else(||(told||state=="outstanding").then_some(key)),
                "landing":queue,"next":action, "latest_main_comment":response
            });
        }
        sample["goals"][id] = json!({
            "source":mission.source,"revision":mission.revision,"closed":goal.closed,
            "previous":before,"accepted":goal.met,"latest_acceptance":accepted,
            "previous_acceptance":previous["latest_acceptance"],
            "previous_open":previous["open"],"open":open,
            "next":"Main to compare the last assessment and report evidence with the original, verify product effect and identify the next unmet condition or recorded wait"
        });
    }
    if let Some(old) = prior["reports"].as_object() {
        for (id, row) in old {
            if !sample["reports"][id].is_null() {
                continue;
            }
            let assessment = journal
                .tasks
                .iter()
                .find(|t| t.id == row["task"])
                .and_then(|t| t.assessments.iter().find(|a| a.report == *id));
            sample["departures"][id] = json!({
                "task":row["task"], "goal":row["goal"], "notice":row["notice"],
                "state":generated::departure(assessment.is_some()),
                "assessment":assessment.map(|a|json!({
                    "id":a.id,"consumer":a.consumer,"verdict":a.verdict,"at":a.recorded_at
                }))
            });
        }
    }
    Ok((
        format!("Sampled goals · {risks} items requiring follow-up"),
        sample.to_string(),
    ))
}

/// A paused or superseded report cannot wake main after a delayed delivery.
/// Read only pending notice keys before consulting the board in the claim transaction.
pub(in crate::workspace) fn refresh<C>(db: &Connection, threads: &[Thread<C>]) -> Result<()> {
    db.execute_batch(
        "CREATE TEMP TABLE IF NOT EXISTS live_premortems(id TEXT PRIMARY KEY) WITHOUT ROWID;
                      DELETE FROM live_premortems;",
    )?;
    let mut pending = db.prepare(
        "SELECT c.id,c.thread FROM workspace_comments c
        WHERE ((c.id GLOB 'premortem-*' AND c.actor='controller')
               OR (c.id GLOB 'worker-idle-*' AND json_extract(c.source,'$.kind')='wait_notice'))
        AND NOT EXISTS(SELECT 1 FROM workspace_acknowledgements a
        JOIN workspace_commissions m ON m.session=a.session AND m.role='main' WHERE a.comment=c.id)",
    )?;
    let mut rows = pending.query([])?;
    let mut questions = None;
    let mut current = None;
    while let Some(row) = rows.next()? {
        let key = row.get_ref(0)?.as_str()?;
        let thread = row.get_ref(1)?.as_str()?;
        let idle = key.starts_with("worker-idle-");
        let observation;
        let event = if idle {
            observation = db.query_row("SELECT json_extract(request,'$.command.sortie')
               FROM workspace_requests WHERE key=?1 AND json_extract(request,'$.command.worker_idle.stage')='alert'",
               [key], |r|r.get::<_,String>(0)).optional()?;
            let Some(event) = observation.as_deref() else {
                continue;
            };
            event
        } else {
            &key["premortem-".len()..]
        };
        let (task, phase, field, report, ready) = if idle {
            (thread, "running", "$.current_sortie", "", false)
        } else if crate::workspace::perf::automatic(thread) {
            if !threads
                .iter()
                .any(|t| t.id == thread && t.route_role.as_deref() == Some("main"))
            {
                continue;
            }
            (thread, "ready", "", "", true)
        } else {
            if current.is_none() {
                current = latest(db)?;
            }
            let Some(view) = current.as_ref() else {
                continue;
            };
            if let Some(wait) = view["checks"][event]["resumable"].as_str() {
                // Live only while the same wait still holds the task and is still released.
                let Some(task) = view["checks"][event]["task"].as_str() else {
                    continue;
                };
                let found: Vec<crate::journal::types::Task> = crate::journal::store::query(
                    db,
                    "SELECT document FROM tasks WHERE id=?1",
                    [task],
                )?;
                let Some(work) = found.first() else { continue };
                if work.latest_report.as_deref() != Some(wait)
                    || resume(wait) != event
                    || !released_now(db, work)?
                {
                    continue;
                }
                if questions.is_none() {
                    questions = Some(conversation::questions(db, threads, None)?);
                }
                if pause(
                    db,
                    threads,
                    questions.as_deref().unwrap_or_default(),
                    task,
                    "",
                    true,
                )?
                .is_none()
                {
                    db.execute("INSERT INTO live_premortems VALUES(?1)", [key])?;
                }
                continue;
            }
            let (bucket, phase, field, report) = if view["checks"][event].is_object() {
                ("checks", "running", "$.current_sortie", "")
            } else {
                ("reports", "reported", "$.latest_report", event)
            };
            let Some(task) = view[bucket][event]["task"].as_str() else {
                continue;
            };
            (
                task,
                phase,
                field,
                report,
                view[bucket][event]["pickup"] == true,
            )
        };
        if ready {
            let basis = db.query_row(
                "SELECT json_extract(document,'$.state.revision'), json_extract(document,'$.state.generation')
                 FROM tasks WHERE id=?1 AND json_extract(document,'$.state.phase')='ready'",
                [task], |r| Ok((r.get::<_, i64>(0)?,r.get::<_, i64>(1)?))
            ).optional()?;
            let Some((r, g)) = basis else { continue };
            if pickup(task, r.try_into()?, g.try_into()?) != event {
                continue;
            }
        } else if !db
            .prepare(
                "SELECT 1 FROM tasks WHERE id=?1 AND json_extract(document,?2)=?3
             AND json_extract(document,'$.state.phase')=?4",
            )?
            .exists([task, field, event, phase])?
        {
            continue;
        }
        if phase == "running"
            && !ready
            && Episode::current(db, task, event)?.as_deref() != idle.then_some(key)
        {
            continue;
        }
        // An installed report's own notice, still deliverable or read by main, names the same action.
        if !report.is_empty()
            && db
                .prepare(
                    "SELECT 1 FROM live_assessments WHERE id=?1 UNION ALL
                    SELECT 1 FROM workspace_acknowledgements a JOIN workspace_commissions m
                    ON m.session=a.session AND m.role='main' WHERE a.comment=?1",
                )?
                .exists([landing::notice::assess_key(task, report)])?
        {
            continue;
        }
        if questions.is_none() {
            questions = Some(conversation::questions(db, threads, None)?);
        }
        if pause(
            db,
            threads,
            questions.as_deref().unwrap_or_default(),
            task,
            report,
            ready,
        )?
        .is_none()
        {
            db.execute("INSERT INTO live_premortems VALUES(?1)", [key])?;
        }
    }
    Ok(())
}
