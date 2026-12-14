//! One durable sample per due run. A notice key belongs to a report across
//! samples, including temporary holds and changes of main.
use super::{Result, generated};
use crate::journal::{generated::Phase, store};
use crate::workspace::{
    board, conversation, duty, landing, repositories, retro, task_time, threads,
    types::{QuestionView, Target, Thread},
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

fn pause(
    db: &Connection,
    threads: &[Thread],
    questions: &[QuestionView],
    task: &str,
    report: &str,
) -> Result<Option<Value>> {
    let relevant: Vec<_> = questions
        .iter()
        .filter(|v| {
            v.question.thread == task
                || v.question
                    .affects
                    .iter()
                    .any(|t| matches!(t,Target::Task{id} if id==task))
        })
        .collect();
    if relevant.is_empty() {
        return Ok(None);
    }
    let task_threads = threads
        .iter()
        .filter(|t| t.id == task)
        .cloned()
        .collect::<Vec<_>>();
    let view = json!({"questions":relevant,"comments":crate::workspace::store::read_comments(db,&task_threads)?});
    landing::manual::report_wait(&view, task, report)
}

pub(super) fn sample(db: &Connection, root: &Path, now: u64) -> Result<(String, String)> {
    let journal = store::show_in(db, root, None)?;
    let threads = threads::all(db)?;
    let questions = conversation::questions(db, &threads, None)?;
    let goals = board::goals(
        &journal,
        &threads,
        &questions,
        repositories::placement::current(db)?,
    );
    let main = duty::main_conversation(db)?;
    let prior = latest(db)?.unwrap_or_default();
    let mut sample = json!({"at":journal.observed_at,"previous_at":prior["at"],"goals":{},"reports":{},"departures":{}});
    let mut risks = 0;
    for goal in goals {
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
        let mut open = json!({});
        for task in tasks
            .clone()
            .filter(|t| !board::generated::finished(t.state.phase))
        {
            let route = threads.iter().find(|t| t.id == task.id);
            let owner = task
                .sorties
                .iter()
                .find(|s| Some(&s.id) == task.current_sortie.as_ref());
            let work = goal
                .work
                .iter()
                .find(|w| w.task == task.id)
                .ok_or("Missing goal work")?;
            open[&task.id] = json!({
                "phase":work.phase,"standing":work.standing,"revision":task.state.revision,
                "session":route.and_then(|t|t.session.as_ref()),"owner":owner.map(|s|&s.owner),
                "sortie":task.current_sortie,"judge":work.judge,"report":task.latest_report
            });
        }
        let previous = &prior["goals"][id];
        sample["goals"][id] = json!({
            "source":mission.source,"revision":mission.revision,"closed":goal.closed,
            "previous":before,"accepted":goal.met,"latest_acceptance":accepted,
            "previous_acceptance":previous["latest_acceptance"],
            "previous_open":previous["open"],"open":open,
            "next":"Main to compare the last assessment and report evidence with the original, verify product effect and identify the next unmet condition or recorded wait"
        });
        for task in tasks.filter(|t| t.state.phase == Phase::Reported) {
            let report = task.reports.last().ok_or("Reported task lacks a report")?;
            let key = format!("premortem-{}", report.id);
            let author: Option<String> = db
                .query_row(
                    "SELECT actor FROM workspace_comments WHERE id=?1",
                    [&key],
                    |r| r.get(0),
                )
                .optional()?;
            let told = author.as_deref() == Some("controller");
            let paused = pause(db, &threads, &questions, &task.id, &report.id)?;
            let age = task_time::seconds(&report.recorded_at)
                .and_then(|at| u64::try_from(at).ok())
                .and_then(|at| now.checked_sub(at));
            let mut state = generated::risk(
                age.unwrap_or_default(),
                paused.is_some(),
                told,
                main.is_some() && author.is_none(),
            );
            let judge = &task.requirements().consumer;
            let action = if paused.is_some() {
                "Respect the recorded wait and check its release"
            } else {
                "Main to compare original and report, check judge handoff and installation evidence"
            };
            if state == "notify"
                && let Some(thread) = &main
            {
                let previous = before
                    .as_u64()
                    .map_or_else(|| "unknown".into(), |n| n.to_string());
                let body = format!(
                    "Goal premortem {id} · accepted {previous} → {}. Task {} report {} since {} still awaits judgment by {judge}. {action}. Check current status before acting. Observation only.",
                    goal.met, task.id, report.id, report.recorded_at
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
                    params![task.id, report.recorded_at],
                    |r| r.get(0),
                )
                .optional()?;
            sample["reports"][&report.id] = json!({
                "goal":id, "task":task.id, "judge":judge, "since":report.recorded_at,
                "age_seconds":age, "state":state, "pause":paused,
                "notice":(told||state=="outstanding").then_some(key),
                "next":action, "latest_main_comment":response
            });
        }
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
        format!("Sampled goals · {risks} overdue reports requiring follow-up"),
        sample.to_string(),
    ))
}

/// A paused or superseded report cannot wake main after a delayed delivery.
/// Read only pending notice keys before consulting the board in the claim transaction.
pub(in crate::workspace) fn refresh(
    db: &Connection,
    threads: &[crate::workspace::types::Thread],
) -> Result<()> {
    db.execute_batch(
        "CREATE TEMP TABLE IF NOT EXISTS live_premortems(id TEXT PRIMARY KEY) WITHOUT ROWID;
                      DELETE FROM live_premortems;",
    )?;
    let mut pending = db.prepare(
        "SELECT c.id FROM workspace_comments c
        WHERE c.id GLOB 'premortem-*' AND c.actor='controller'
        AND NOT EXISTS(SELECT 1 FROM workspace_acknowledgements a
        JOIN workspace_commissions m ON m.session=a.session AND m.role='main' WHERE a.comment=c.id)",
    )?;
    let mut rows = pending.query([])?;
    let mut questions = None;
    let mut current = None;
    while let Some(row) = rows.next()? {
        let key = row.get_ref(0)?.as_str()?;
        let report = &key["premortem-".len()..];
        if current.is_none() {
            current = latest(db)?;
        }
        let Some(task) = current
            .as_ref()
            .and_then(|v| v["reports"][report]["task"].as_str())
        else {
            continue;
        };
        if !db
            .prepare(
                "SELECT 1 FROM tasks WHERE id=?1 AND json_extract(document,'$.latest_report')=?2
             AND json_extract(document,'$.state.phase')='reported'",
            )?
            .exists([task, report])?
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
        )?
        .is_none()
        {
            db.execute("INSERT INTO live_premortems VALUES(?1)", [key])?;
        }
    }
    Ok(())
}
