//! Idle workers and empty slots offered independent work.
//!
//! Definitions, so every number on the situation board can be checked against a record:
//! a goal has an idle worker when one of its tasks has a latest delivered or waiting
//! report and its phase is reported or waiting; the idle time is the journal snapshot
//! time minus that report's time. A task is a candidate exactly when the Lean
//! `offerable` rule holds with an idle worker and a free slot: ready, untaken, unheld
//! and with no open predecessor question. ac has no task dependency field, so an
//! incomplete predecessor is an open question on the task. Held work is a waiting
//! report, a thread hold, or ready work a new start would refuse (`kind` `slot`, `peer` or
//! `unread`, read once with the goal rows from the slot and peer ledgers); its grounds and
//! releaser come from the report, the hold record or that start hold, and offering never
//! clears it. A slot count is not in the journal;
//! `ac workspace look` reads it locally and shows no number without a source.

use super::board::{Goal, ThreadView, generated};
use super::task_time;
use super::types::{QuestionView, Target};
use crate::journal::generated::Phase;
use crate::journal::types::{Journal, Outcome, Task};
use serde::Serialize;
use std::collections::HashMap;

#[derive(Serialize)]
pub struct Candidate {
    pub task: String,
    pub title: String,
}

#[derive(Serialize)]
pub struct GoalOffer {
    pub goal: String,
    pub title: String,
    pub idle_since: Option<String>,
    pub idle_seconds: Option<u64>,
    pub candidates: Vec<Candidate>,
}

#[derive(Serialize)]
pub struct HeldWork {
    /// `waiting`, `hold`, `slot`, `peer` or `unread`.
    pub kind: &'static str,
    pub task: String,
    pub title: String,
    pub goal: String,
    /// The hold grounds: the waiting report summary or the hold reason.
    pub grounds: String,
    /// Who holds the release: the report actor or the hold actor.
    pub by: String,
    /// The observable change that resumes it, when the report names one.
    pub resume_when: Option<String>,
    pub report: String,
}

#[derive(Serialize)]
pub struct IdleOffer {
    pub observed_at: String,
    pub goals: Vec<GoalOffer>,
    pub held: Vec<HeldWork>,
}

fn title_of(task: &Task) -> String {
    task.revisions
        .last()
        .map(|rev| rev.title.clone())
        .unwrap_or_else(|| task.id.clone())
}

/// The latest report of a task, earliest first by recorded time.
fn latest_report(task: &Task) -> Option<&crate::journal::types::Report> {
    let mut reports: Vec<_> = task.reports.iter().collect();
    reports.sort_by(|a, b| a.recorded_at.cmp(&b.recorded_at));
    reports.last().copied()
}

fn open_question(
    questions: &[QuestionView],
    task: &Task,
    thread_task: &HashMap<String, String>,
) -> bool {
    questions.iter().any(|q| {
        q.answer.is_none()
            && q.current
            && (thread_task
                .get(&q.question.thread)
                .is_some_and(|id| id == &task.id)
                || q.question
                    .affects
                    .iter()
                    .any(|t| matches!(t, Target::Task { id } if id == &task.id)))
    })
}

/// Idle since: the latest delivered or waiting report of a reported or waiting
/// task in this mission, as the observer's snapshot time minus that report.
fn idle_since(journal: &Journal, mission: &str) -> Option<(String, Option<u64>)> {
    let mut best: Option<&crate::journal::types::Report> = None;
    for task in &journal.tasks {
        if task.mission != mission {
            continue;
        }
        if !matches!(task.state.phase, Phase::Reported | Phase::Waiting) {
            continue;
        }
        let Some(report) = latest_report(task) else {
            continue;
        };
        if !matches!(report.outcome, Outcome::Delivered | Outcome::Waiting) {
            continue;
        }
        let latest = best.is_none_or(|b| report.recorded_at > b.recorded_at);
        if latest {
            best = Some(report);
        }
    }
    let report = best?;
    let seconds = match (
        task_time::seconds(&report.recorded_at),
        task_time::seconds(&journal.observed_at),
    ) {
        (Some(at), Some(now)) if at >= 0 && now >= 0 => Some(generated::idle_seconds(
            u64::try_from(at).unwrap_or(0),
            u64::try_from(now).unwrap_or(0),
        )),
        _ => None,
    };
    Some((report.recorded_at.clone(), seconds))
}

pub fn project(
    journal: &Journal,
    threads: &[ThreadView],
    questions: &[QuestionView],
    board: &[Goal],
    holds: &HashMap<String, (String, String)>,
) -> IdleOffer {
    let starts: HashMap<&str, _> = board
        .iter()
        .flat_map(|goal| &goal.work)
        .filter_map(|work| Some((work.task.as_str(), work.start.as_ref()?)))
        .collect();
    let mut held_seconds: HashMap<&str, u64> = HashMap::new();
    let mut thread_task: HashMap<String, String> = HashMap::new();
    for thread in threads {
        if let Target::Task { id } = &thread.thread.target {
            held_seconds.insert(id.as_str(), thread.thread.hold_seconds);
            thread_task.insert(thread.thread.id.clone(), id.clone());
        }
    }
    let mut goals: Vec<GoalOffer> = Vec::new();
    let mut held: Vec<HeldWork> = Vec::new();
    let mut missions: Vec<&str> = journal.tasks.iter().map(|t| t.mission.as_str()).collect();
    missions.sort();
    missions.dedup();
    for mission in missions {
        let tasks: Vec<&Task> = journal
            .tasks
            .iter()
            .filter(|t| t.mission == mission)
            .collect();
        let title = journal
            .missions
            .iter()
            .find(|m| m.id == mission)
            .and_then(|m| m.revisions.last())
            .map(|rev| rev.title.clone())
            .unwrap_or_else(|| mission.to_owned());
        let (since, seconds) = match idle_since(journal, mission) {
            Some((at, secs)) => (Some(at), secs),
            None => (None, None),
        };
        let idle = since.is_some();
        let mut candidates = Vec::new();
        for task in &tasks {
            if task.state.phase == Phase::Waiting
                && let Some(report) = latest_report(task)
                && report.outcome == Outcome::Waiting
            {
                held.push(HeldWork {
                    kind: "waiting",
                    task: task.id.clone(),
                    title: title_of(task),
                    goal: task.mission.clone(),
                    grounds: report.summary.clone(),
                    by: report.actor.clone(),
                    resume_when: report.resume_when.clone(),
                    report: report.id.clone(),
                });
                continue;
            }
            let taken = task.current_sortie.is_some();
            let held_flag = held_seconds.get(task.id.as_str()).copied().unwrap_or(0) > 0;
            if held_flag {
                let (reason, actor) = holds
                    .get(&task.id)
                    .cloned()
                    .unwrap_or_else(|| ("기록 없음".to_owned(), "기록 없음".to_owned()));
                held.push(HeldWork {
                    kind: "hold",
                    task: task.id.clone(),
                    title: title_of(task),
                    goal: task.mission.clone(),
                    grounds: reason,
                    by: actor,
                    resume_when: None,
                    report: String::new(),
                });
                continue;
            }
            if let Some(start) = starts.get(task.id.as_str()) {
                held.push(HeldWork {
                    kind: start.kind,
                    task: task.id.clone(),
                    title: title_of(task),
                    goal: task.mission.clone(),
                    grounds: start.grounds.clone(),
                    by: start.by.clone(),
                    resume_when: Some(start.next.clone()),
                    report: String::new(),
                });
            }
            let held_flag = held_flag || starts.contains_key(task.id.as_str());
            let predecessor = open_question(questions, task, &thread_task);
            let ready = task.state.phase == Phase::Ready;
            if generated::offerable(idle, true, ready, taken, held_flag, predecessor) {
                candidates.push(Candidate {
                    task: task.id.clone(),
                    title: title_of(task),
                });
            }
        }
        candidates.sort_by(|a, b| a.task.cmp(&b.task));
        if idle && !candidates.is_empty() {
            goals.push(GoalOffer {
                goal: mission.to_owned(),
                title,
                idle_since: since,
                idle_seconds: seconds,
                candidates,
            });
        }
    }
    held.sort_by(|a, b| a.task.cmp(&b.task));
    IdleOffer {
        observed_at: journal.observed_at.clone(),
        goals,
        held,
    }
}
