use super::Result;
use crate::board::threads::generated::Asking;
use crate::board::{self, conversation, task_time, types::QuestionView, types::Thread};
use crate::journal::{
    prerequisites,
    types::{Report, Task},
};
use rusqlite::Connection;
use serde_json::{Value, json};

fn event(wait: &str) -> String {
    format!("resume-{}", crate::storage::digest(wait.as_bytes()))
}

pub(crate) fn untaken(
    released: bool,
    start: Option<&crate::board::StartHold>,
    since: &str,
) -> String {
    match start {
        _ if released => format!("is released by accepted prerequisites, untaken since {since}"),
        Some(start) => format!(
            "is ready but held by an earlier start ({}), ready since {since}",
            start.grounds
        ),
        None => format!("has been ready without a take since {since}"),
    }
}

pub(crate) fn pickup<'a>(
    task: &'a Task,
    wait: Option<&'a Report>,
    tasks: &'a [Task],
    (sampled, old, now): (&Value, &Value, &Value),
) -> Option<(String, &'a str)> {
    let wait = wait.filter(|_| sampled.is_string())?;
    unchanged(old, now).then(|| (event(&wait.id), since(task, wait, tasks)))
}

fn unchanged(old: &Value, now: &Value) -> bool {
    super::generated::same_observation(old["phase"] == now["phase"], old["report"] == now["report"])
}

pub(crate) fn released<'a>(task: &'a Task, tasks: &[Task]) -> Option<&'a Report> {
    prerequisites::current_wait(task)
        .filter(|_| prerequisites::released(task, prerequisites::among(tasks)))
}

fn since<'a>(task: &'a Task, wait: &'a Report, tasks: &'a [Task]) -> &'a str {
    prerequisites::holds(task)
        .flat_map(|w| &w.after)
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

pub(crate) fn pause<C>(
    db: &Connection,
    threads: &[Thread<C>],
    (questions, wait): (&[QuestionView], board::ReportWait),
    task: &str,
    report: &str,
    pickup: bool,
) -> Result<Option<Value>> {
    // The pool's thread hold on ready work (`idle_offer`) pauses its pickup check alike.
    if pickup && board::threads::task_held(threads, task) {
        let (reason, by) = board::threads::hold_detail(db, task)?.unwrap_or_default();
        return Ok(Some(json!({"hold":reason,"by":by})));
    }
    wait(db, questions, task, report)
}

pub(crate) fn live_question<C>(
    threads: &[Thread<C>],
    questions: &[QuestionView],
    task: &str,
) -> bool {
    board::row::asks(threads, questions)
        .iter()
        .any(|(target, affects, state)| {
            matches!(state, Asking::Waiting | Asking::Yours)
                && crate::board::threads::generated::undecided(task, target, affects, *state)
        })
}
pub(crate) fn live<C>(
    db: &Connection,
    threads: &[Thread<C>],
    (questions, wait): (&mut Option<Vec<QuestionView>>, board::ReportWait),
    (view, event): (&Value, &str),
) -> Result<Option<bool>> {
    let check = &view["checks"][event];
    let Some(waited) = check["resumable"].as_str() else {
        return Ok(None);
    };
    if !released_now(db, check, waited, event)? {
        return Ok(Some(false));
    }
    let task = check["task"].as_str().unwrap_or_default();
    if questions.is_none() {
        *questions = Some(conversation::questions(db, threads, None)?);
    }
    let asked = questions.as_deref().unwrap_or_default();
    let undecided = live_question(threads, asked, task);
    Ok(Some(
        !undecided && pause(db, threads, (asked, wait), task, "", true)?.is_none(),
    ))
}

fn released_now(db: &Connection, check: &Value, wait: &str, key: &str) -> Result<bool> {
    let Some(task) = check["task"].as_str() else {
        return Ok(false);
    };
    let found: Vec<Task> =
        crate::journal::store::query(db, "SELECT document FROM tasks WHERE id=?1", [task])?;
    let Some(work) = found.first() else {
        return Ok(false);
    };
    if work.latest_report.as_deref() != Some(wait) || event(wait) != key {
        return Ok(false);
    }
    let named = prerequisites::named(db, work)?;
    Ok(prerequisites::released(work, prerequisites::among(&named)))
}

#[cfg(test)]
mod tests {
    use crate::journal::generated::Phase;
    use crate::journal::types::{
        Assessment, Expected, Outcome, Prerequisite, Report, Task, TaskRevision, Verdict,
    };

    fn task(id: &str, phase: Phase) -> Task {
        let mut task = Task::new(
            id.into(),
            "m".into(),
            TaskRevision {
                revision: 1,
                mission_revision: 1,
                title: id.into(),
                requirements: "1. Counterexample: x".into(),
                consumer: "c".into(),
                authority: "a".into(),
                reason: "r".into(),
                actor: "o".into(),
                recorded_at: "2026-12-21T00:00:00Z".into(),
            },
            None,
            None,
        );
        task.state.phase = phase;
        task.state.revision = 1;
        task
    }

    fn basis() -> Expected {
        Expected {
            mission_revision: 1,
            revision: 1,
            generation: 1,
        }
    }

    fn wait(id: &str, after: &str, at: &str) -> Report {
        Report {
            id: id.into(),
            sortie: "s".into(),
            basis: basis(),
            actor: "o".into(),
            outcome: Outcome::Waiting,
            summary: "r".into(),
            resume_when: Some("w".into()),
            evidence: vec![],
            commit: None,
            gate: None,
            after: vec![Prerequisite {
                task: after.into(),
                revision: 1,
            }],
            question: None,
            recorded_at: at.into(),
        }
    }

    fn accepted(id: &str, at: &str) -> Task {
        let mut t = task(id, Phase::Accepted);
        t.assessments.push(Assessment {
            id: format!("{id}-accept"),
            report: format!("{id}-report"),
            basis: basis(),
            consumer: "c".into(),
            verdict: Verdict::Accept,
            summary: "ok".into(),
            evidence: vec![],
            recorded_at: at.into(),
        });
        t
    }

    #[test]
    fn an_earlier_hold_accepted_last_dates_the_release() {
        let mut a = task("a", Phase::Waiting);
        a.reports.push(wait("a-wait1", "b", "2026-12-21T01:00:00Z"));
        a.reports.push(wait("a-wait2", "c", "2026-12-21T02:00:00Z"));
        a.latest_report = Some("a-wait2".into());
        a.current_sortie = Some("s".into());
        let tasks = [
            a.clone(),
            accepted("b", "2026-12-21T05:00:00Z"),
            accepted("c", "2026-12-21T03:00:00Z"),
        ];
        let current = super::released(&a, &tasks).expect("every hold is accepted");
        assert_eq!(current.id, "a-wait2");
        assert_eq!(super::since(&a, current, &tasks), "2026-12-21T05:00:00Z");
    }
}
