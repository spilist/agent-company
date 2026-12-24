//! One task's Board row, built the same way for the Board's goals and the installed-report notice.
use super::{GoalCondition, GoalWork, StartHold, generated, generated::Asking, object, repository};
use crate::journal::types::{GateStatus, Outcome};
use crate::workspace::types::{QuestionView, Thread};

/// What each question asks about: its conversation's target, the work it affects and its state.
pub(in crate::workspace) type Ask = (Option<String>, Vec<String>, Asking);

pub(in crate::workspace) fn asks<C>(threads: &[Thread<C>], questions: &[QuestionView]) -> Vec<Ask> {
    questions
        .iter()
        .map(|q| {
            let target = threads.iter().find(|t| t.id == q.question.thread);
            let affects: Vec<_> = q.question.affects.iter().filter_map(object).collect();
            (target.and_then(|t| object(&t.target)), affects, q.state)
        })
        .collect()
}

/// One task's row as every reader builds it: the Board's goals and the installed-report notice.
pub(in crate::workspace) fn work_row<C>(
    task: &crate::journal::types::Task,
    mission: &Option<String>,
    threads: &[Thread<C>],
    asks: &[Ask],
    start: Option<StartHold>,
    mains: &crate::workspace::lifecycle::Mains,
) -> GoalWork {
    let asked = |yours: bool| {
        asks.iter().any(|(target, affects, state)| {
            (!yours || *state == Asking::Yours)
                && generated::undecided(&task.id, target, affects, *state)
        })
    };
    let undecided = asked(false);
    let square = generated::condition_square(task.state.phase, undecided);
    let mut standing = generated::work_label(
        asked(true),
        undecided,
        start.is_some(),
        start.as_ref().is_some_and(|hold| hold.kind == "unread"),
        task.state.phase,
    );
    if let Some(hold) = start.as_ref().filter(|hold| !hold.who.is_empty()) {
        standing = format!("{standing} · {}", hold.who);
    }
    if task.state.phase == crate::journal::generated::Phase::Reported
        && let Some(report) = task
            .latest_report
            .as_deref()
            .and_then(|id| task.reports.iter().find(|r| r.id == id))
        && report.outcome == Outcome::Delivered
        && let Some(gate) = report.gate.as_ref()
    {
        let reason: String = gate.observation.chars().take(120).collect();
        let queued = report.evidence.iter().any(|e| e.reference == "ac:queue");
        match gate.status {
            GateStatus::Fail => {
                standing = format!("Gate failed · not queued · verify again · {reason}")
            }
            GateStatus::NotRun if queued => {
                standing = format!("Gate not run · not queued · supply a passing gate · {reason}")
            }
            _ => {}
        }
    }
    let mut row = GoalWork {
        repository: repository::repository_of(&task.repository, mission),
        conditions: conditions_of(
            &task.requirements().title,
            &task.requirements().requirements,
        )
        .into_iter()
        .map(|text| GoalCondition { text, square })
        .collect(),
        task: task.id.clone(),
        title: task.requirements().title.clone(),
        judge: mains.judge(task),
        phase: task.state.phase,
        label: generated::phase_label(task.state.phase),
        standing,
        start,
        queued: false,
        held: false,
        undecided,
        accepted: None,
        since: None,
        dated_by: None,
        stopped: None,
        asked: None,
        why: None,
        resumes_by: None,
        resumer: None,
        holder: None,
    };
    row.apply_hold(
        task.state.phase == crate::journal::generated::Phase::Ready
            && crate::workspace::threads::task_held(threads, &task.id),
    );
    row
}

/// The numbered lines of a task's requirements; a task with none is one condition, its title.
pub(in crate::workspace) fn conditions_of(title: &str, requirements: &str) -> Vec<String> {
    let mut found: Vec<String> = vec![];
    for line in requirements.lines() {
        if let Some(condition) = crate::journal::numbered_condition(line) {
            found.push(condition.to_owned());
        } else if let Some(last) = found.last_mut()
            && !line.trim().is_empty()
        {
            last.push(' ');
            last.push_str(line.trim());
        }
    }
    if found.is_empty() {
        found.push(title.to_owned());
    }
    found
}
