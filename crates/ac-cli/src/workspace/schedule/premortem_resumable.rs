use super::Result;
use crate::journal::{
    generated::Phase,
    prerequisites,
    types::{Report, Task},
};
use crate::workspace::{board, conversation, task_time, types::QuestionView, types::Thread};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{Value, json};

pub(super) fn event(wait: &str) -> String {
    format!("resume-{}", crate::storage::digest(wait.as_bytes()))
}

pub(super) fn unchanged(old: &Value, now: &Value) -> bool {
    super::generated::same_observation(old["phase"] == now["phase"], old["report"] == now["report"])
}

pub(super) fn released<'a>(task: &'a Task, tasks: &[Task]) -> Option<&'a Report> {
    let current = |id: &str| {
        let found = tasks.iter().find(|t| t.id == id)?;
        Some((found.state.phase, found.state.revision))
    };
    prerequisites::current_wait(task).filter(|_| prerequisites::released(task, current))
}

/// When the wait was released: the later of the current wait and the last assessment of every
/// prerequisite any hold of the sortie names, so an earlier hold accepted last dates the release.
pub(super) fn since<'a>(task: &'a Task, wait: &'a Report, tasks: &'a [Task]) -> &'a str {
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

fn current(db: &Connection, id: &str) -> Result<Option<(Phase, u64)>> {
    let found: Option<(String, i64)> = db
        .query_row(
            "SELECT json_extract(document,'$.state.phase'),json_extract(document,'$.state.revision') FROM tasks WHERE id=?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((phase, revision)) = found else {
        return Ok(None);
    };
    Ok(Some((
        serde_json::from_value(json!(phase))?,
        u64::try_from(revision)?,
    )))
}

pub(super) fn refresh<C>(
    db: &Connection,
    threads: &[Thread<C>],
    questions: &mut Option<Vec<QuestionView>>,
    (check, wait, event, key): (&Value, &str, &str, &str),
) -> Result<()> {
    if !live(db, check, wait, event)? {
        return Ok(());
    }
    let task = check["task"].as_str().unwrap_or_default();
    if questions.is_none() {
        *questions = Some(conversation::questions(db, threads, None)?);
    }
    let asked = questions.as_deref().unwrap_or_default();
    let undecided = board::row::asks(threads, asked)
        .iter()
        .any(|(target, affects, state)| board::generated::undecided(task, target, affects, *state));
    if !undecided && super::pause(db, threads, asked, task, "", true)?.is_none() {
        db.execute("INSERT INTO live_premortems VALUES(?1)", [key])?;
    }
    Ok(())
}

fn live(db: &Connection, check: &Value, wait: &str, key: &str) -> Result<bool> {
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
    let mut states = std::collections::HashMap::new();
    for p in prerequisites::holds(work).flat_map(|w| &w.after) {
        states.insert(p.task.clone(), current(db, &p.task)?);
    }
    Ok(prerequisites::released(work, |id| {
        states.get(id).copied().flatten()
    }))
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
        // A waits for B at 01:00, then again for C at 02:00. C is accepted at 03:00, B last at 05:00.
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
        // Released only when B was accepted, so the pickup notice is not already overdue at 05:00.
        assert_eq!(super::since(&a, current, &tasks), "2026-12-21T05:00:00Z");
    }
}
