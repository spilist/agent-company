use super::super::{
    Result, authority,
    board::Goal,
    lifecycle,
    types::{Capability, QuestionView, Target, Thread},
};
use crate::journal::{
    GoalOutcome, Journal, outcomes,
    types::{Mission, MissionRevision, Task},
};
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use serde_json::{Value, json};
use std::path::Path;

pub(super) fn normalize(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(super) fn numbered_conditions(intent: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for line in intent.lines() {
        if let Some(condition) = crate::journal::numbered_condition(line) {
            found.push(condition.to_owned());
        } else if let Some(last) = found.last_mut()
            && !line.trim().is_empty()
        {
            last.push(' ');
            last.push_str(line.trim());
        }
    }
    found
}

pub(super) fn request(board: &Value) -> Option<Value> {
    let open = board["uncovered"].as_object()?;
    let condition = open.get("condition")?.as_str()?;
    let title: String =
        format!("Verify prior results and complete only missing work — {condition}")
            .chars()
            .take(120)
            .collect();
    Some(json!({"key": open.get("key")?, "acting": null, "command": {
        "operation": "work",
        "thread": open.get("thread")?,
        "basis": open.get("basis")?,
        "mission": open.get("mission")?,
        "mission_revision": open.get("revision")?,
        "title": title,
        "requirements": format!("1. {condition}"),
        "consumer": open.get("consumer")?,
        "session": null,
        "repository": open.get("repository").cloned().unwrap_or(Value::Null),
    }}))
}

pub(super) fn open(endpoint: &str, key: &Path, board: &Value) -> Result<Option<String>> {
    let Some(request) = request(board) else {
        return Ok(None);
    };
    let receipt =
        super::super::client::acting_call(endpoint, key, None, "commands", Some(&request))?;
    Ok(Some(
        receipt["result"]["object"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
    ))
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Uncovered {
    pub mission: String,
    pub title: String,
    pub revision: u64,
    pub condition: String,
    pub thread: String,
    pub basis: serde_json::Value,
    pub consumer: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repository: Option<String>,
    pub key: String,
}

pub(super) fn uncovered_conditions<'a, C>(
    journal: &'a Journal,
    goals: &[Goal],
    threads: &[Thread<C>],
    questions: &[QuestionView],
) -> Vec<(&'a Mission, &'a MissionRevision, String)> {
    let mut ordered: Vec<&Goal> = goals.iter().collect();
    ordered.sort_by(|a, b| a.mission.cmp(&b.mission));
    let mut found = Vec::new();
    for goal in ordered {
        if !(goal.awaiting_outcome || goal.outcome == Some(GoalOutcome::Legacy))
            || goal
                .work
                .iter()
                .any(|work| work.undecided && (questions.is_empty() || work.live_undecided))
            || goal_question(&goal.mission, threads, questions)
        {
            continue;
        }
        let Some(mission) = journal.missions.iter().find(|m| m.id == goal.mission) else {
            continue;
        };
        let latest = mission.current();
        if latest.amended.is_some() {
            continue;
        }
        let conditions = numbered_conditions(&latest.intent);
        if conditions.is_empty() {
            continue;
        }
        let tasks: Vec<&Task> = journal
            .tasks
            .iter()
            .filter(|t| t.mission == goal.mission)
            .collect();
        let covered = coverage(&tasks);
        if let Some(condition) = conditions
            .into_iter()
            .find(|condition| !covered.contains(&normalize(condition)))
        {
            found.push((mission, latest, condition));
        }
    }
    found
}

fn coverage(tasks: &[&Task]) -> std::collections::HashSet<String> {
    tasks
        .iter()
        .flat_map(|task| numbered_conditions(&task.requirements().requirements))
        .map(|condition| normalize(&condition))
        .collect()
}

pub fn open_once(db: &Connection, mission: &str, requirements: &str) -> Result<()> {
    let Some(condition) = requirements.strip_prefix("1. ") else {
        return Ok(());
    };

    let tasks: Vec<Task> = crate::journal::store::query(
        db,
        "SELECT document FROM tasks WHERE json_extract(document,'$.mission')=?1",
        [mission],
    )?;
    let tasks: Vec<&Task> = tasks.iter().collect();
    if coverage(&tasks).contains(&normalize(condition)) {
        return Err("The goal condition is already covered by a task".into());
    }
    let phases: Vec<_> = tasks.iter().map(|task| task.state.phase).collect();
    if phases.is_empty() || !crate::journal::generated::work_finished(&phases) {
        return Err("The goal has unfinished work".into());
    }
    let outcomes = outcomes::query(db, Some(mission))?;
    let key = outcomes::work_key(tasks.iter().copied());
    if outcomes::applied(&outcomes, mission, &key)
        .is_some_and(|row| row.outcome != GoalOutcome::Legacy)
    {
        return Err("The goal already has a recorded outcome".into());
    }
    Ok(())
}

fn goal_question<C>(mission: &str, threads: &[Thread<C>], questions: &[QuestionView]) -> bool {
    let goal = Target::Mission {
        id: mission.to_owned(),
    };
    questions.iter().any(|q| {
        matches!(
            q.state,
            crate::generated::Asking::Waiting | crate::generated::Asking::Yours
        ) && (q.question.affects.contains(&goal)
            || threads
                .iter()
                .any(|t| t.id == q.question.thread && t.target == goal))
    })
}

pub fn uncovered<C>(
    db: &Connection,
    journal: &Journal,
    goals: &[Goal],
    (threads, questions): (&[Thread<C>], &[QuestionView]),
    mains: &lifecycle::Mains,
    viewer: Option<&str>,
) -> Result<Option<Uncovered>> {
    for (mission, revision, condition) in uncovered_conditions(journal, goals, threads, questions) {
        if let Some(viewer) = viewer
            && authority::find(
                db,
                viewer,
                Some(&format!("mission:{}", mission.id)),
                Capability::Create,
            )?
            .is_none()
        {
            continue;
        }
        let thread: Option<String> = db
            .query_row(
                "SELECT thread FROM workspace_interpretations
                 WHERE json_extract(document,'$.kind')='mission'
                   AND json_extract(document,'$.object')=?1
                 ORDER BY rowid DESC LIMIT 1",
                [&mission.id],
                |row| row.get(0),
            )
            .optional()?;
        let Some(thread) = thread else { continue };
        if let Some(viewer) = viewer
            && authority::find(
                db,
                viewer,
                Some(&super::super::threads::target(db, &thread)?.key()),
                Capability::Create,
            )?
            .is_none()
        {
            continue;
        }
        let basis = serde_json::to_value(super::super::threads::basis(db, &thread)?)?;
        let count = journal
            .tasks
            .iter()
            .filter(|task| task.mission == mission.id)
            .count();
        let digest = crate::storage::digest(
            format!("{}:{}:{count}:{condition}", mission.id, revision.revision).as_bytes(),
        );
        return Ok(Some(Uncovered {
            mission: mission.id.clone(),
            title: revision.title.clone(),
            revision: revision.revision,
            condition,
            thread,
            basis,
            consumer: mains.live.clone().unwrap_or_else(|| "commander".into()),
            repository: mission.repository.clone(),
            key: format!("next-{}", &digest[..48]),
        }));
    }
    Ok(None)
}

#[cfg(test)]
#[path = "next_create_tests.rs"]
mod tests;
