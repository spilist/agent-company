use super::super::{
    Result,
    board::{Goal, GoalWork, generated as board_generated},
    perf::Perf,
    types::{QuestionView, Target, Thread},
};
use crate::journal::{GoalOutcome, Journal, generated::Phase, prerequisites::By, types::Task};
use rusqlite::Connection;
use serde::Serialize;

pub use super::next_create::{Uncovered, open_once, uncovered};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NextWork {
    pub action: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mission: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub condition: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phase: Option<Phase>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actor: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<u64>,
    pub reason: String,
}

pub fn board_line_of(view: &serde_json::Value) -> Vec<String> {
    let text =
        |value: &serde_json::Value, name: &str| value[name].as_str().unwrap_or("-").to_owned();
    let mut lines = Vec::new();
    let next = &view["next"];
    if next.is_object() {
        lines.push(format!(
            "next {} {} {} {} {}",
            text(next, "action"),
            text(next, "task"),
            text(next, "mission"),
            text(next, "actor"),
            text(next, "reason")
        ));
    }
    let open = &view["uncovered"];
    if open.is_object() {
        lines.push(format!(
            "uncovered {} revision {} (opened as work by main or a free cron member holding create on it): {}",
            text(open, "mission"),
            open["revision"],
            text(open, "condition")
        ));
    }
    lines
}

fn object(target: &Target) -> Option<String> {
    match target {
        Target::Task { id } | Target::Mission { id } => Some(id.clone()),
        _ => None,
    }
}

fn pending_question<'a, C>(
    task: &str,
    threads: &[Thread<C>],
    questions: &'a [QuestionView],
) -> Option<&'a QuestionView> {
    questions.iter().find(|q| {
        let target = threads
            .iter()
            .find(|t| t.id == q.question.thread)
            .and_then(|t| object(&t.target));
        let affects: Vec<String> = q.question.affects.iter().filter_map(object).collect();
        board_generated::undecided(task, &target, &affects, q.state)
            && q.state != crate::workspace::board::generated::Asking::Answered
    })
}

fn cost_limited(db: &Connection, task: &Task) -> bool {
    let Some(sortie) = task.current_sortie.as_deref() else {
        return false;
    };
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_requests
         WHERE json_extract(request,'$.command.operation')='wait'
           AND json_extract(request,'$.command.task')=?1
           AND json_extract(request,'$.command.sortie')=?2
           AND json_extract(request,'$.command.worker_limit') IS NOT NULL)",
        [task.id.as_str(), sortie],
        |row| row.get::<_, bool>(0),
    )
    .unwrap_or(false)
}

fn condition_label(work: &GoalWork) -> String {
    work.conditions
        .iter()
        .find(|condition| {
            !matches!(
                condition.square,
                board_generated::Square::Met | board_generated::Square::Dropped
            )
        })
        .map(|condition| condition.text.clone())
        .unwrap_or_else(|| work.title.clone())
}

fn blocked(mission: &Goal, work: &GoalWork, reason: String) -> NextWork {
    NextWork {
        action: "stop",
        mission: Some(mission.mission.clone()),
        task: Some(work.task.clone()),
        title: Some(work.title.clone()),
        condition: Some(condition_label(work)),
        phase: Some(work.phase),
        actor: None,
        why: None,
        revision: None,
        reason,
    }
}

fn route(
    action: &'static str,
    goal: &Goal,
    work: &GoalWork,
    actor: Option<String>,
    reason: &str,
) -> NextWork {
    NextWork {
        action,
        actor,
        ..blocked(goal, work, reason.to_owned())
    }
}

pub fn project<C>(
    db: &Connection,
    journal: &Journal,
    (goals, selection): (&[Goal], &[serde_json::Value]),
    (threads, questions): (&[Thread<C>], &[QuestionView]),
    perf: &Perf,
    reviewers: &std::collections::HashMap<String, String>,
    uncovered: Option<&Uncovered>,
) -> Result<Option<NextWork>> {
    let tasks: Vec<&Task> = journal.tasks.iter().collect();
    let task_by_id = |id: &str| tasks.iter().find(|t| t.id == id).copied();
    let thread_of = |id: &str| {
        threads
            .iter()
            .find(|t| matches!(&t.target, Target::Task { id: task } if task == id && t.id == id))
    };
    let actor_of = |goal: &Goal, work: &GoalWork| {
        if let Some(resumer) = &work.resumer {
            return resumer.clone();
        }
        board_generated::turn_who(
            super::super::perf::automatic(&work.task),
            board_generated::pulse_turn(goal.closed, work.undecided, work.phase),
            &work.judge,
            thread_of(&work.task).map_or(&None, |t| &t.session),
        )
    };
    let selected = super::selection::first(selection).and_then(|task| {
        goals
            .iter()
            .flat_map(|goal| goal.work.iter().map(move |work| (goal, work)))
            .find(|(_, work)| work.task == task)
    });
    let mut ordered: Vec<&Goal> = goals.iter().collect();
    ordered.sort_by(|a, b| a.mission.cmp(&b.mission));
    let mut blocked_candidate: Option<NextWork> = None;
    let create_candidate = uncovered.map(|open| NextWork {
        action: "create",
        mission: Some(open.mission.clone()),
        task: None,
        title: Some(open.title.clone()),
        condition: Some(open.condition.clone()),
        phase: None,
        actor: Some("main".into()),
        why: Some(format!("revision {}", open.revision)),
        revision: Some(open.revision),
        reason: format!("goal revision condition has no task: {}", open.condition),
    });
    let mut open_without_work: Option<&Goal> = None;
    let mut awaiting_outcome: Option<&Goal> = None;
    for goal in &ordered {
        if goal.closed {
            continue;
        }
        if goal.work.is_empty() {
            open_without_work.get_or_insert(goal);
            continue;
        }
        if goal.awaiting_outcome {
            awaiting_outcome.get_or_insert(goal);
            continue;
        }
        let mut work_rows: Vec<&GoalWork> = goal
            .work
            .iter()
            .filter(|work| !matches!(work.phase, Phase::Accepted | Phase::Cancelled))
            .collect();
        work_rows.sort_by(|a, b| a.task.cmp(&b.task));
        for work in work_rows {
            if work.undecided {
                let question = pending_question(&work.task, threads, questions);
                let reason = question.map_or_else(
                    || format!("approval_shortage:{}@unknown", work.task),
                    |q| {
                        format!(
                            "approval_shortage:{}@{}@{}",
                            q.question.id, q.question.respondent, work.task
                        )
                    },
                );
                blocked_candidate.get_or_insert(blocked(goal, work, reason));
                continue;
            }
            let Some(task) = task_by_id(&work.task) else {
                continue;
            };
            if work.phase == Phase::Running && cost_limited(db, task) {
                blocked_candidate.get_or_insert(blocked(
                    goal,
                    work,
                    format!("cost_limit:{}", work.task),
                ));
                continue;
            }
            let turn = board_generated::pulse_turn(goal.closed, work.undecided, work.phase);
            let next = board_generated::turn_next(
                work.held || work.start.is_some(),
                work.queued,
                turn,
                work.phase,
            );
            let who = actor_of(goal, work);
            let owner = || {
                who.clone()
                    .or_else(|| thread_of(&work.task).and_then(|t| t.session.clone()))
            };
            let next = if super::selection::offers(selection, &work.task) {
                board_generated::Next::Take
            } else {
                next
            };
            match next {
                board_generated::Next::Take => {
                    let ready = "ready for a member with work authority to take";
                    if let Some((goal, work)) = selected {
                        let actor = actor_of(goal, work);
                        return Ok(Some(route("take", goal, work, actor, ready)));
                    }
                    let (reserved, codes) = super::selection::withheld(selection, &work.task);
                    if reserved && who.is_some() {
                        return Ok(Some(route("take", goal, work, who, ready)));
                    }
                    blocked_candidate.get_or_insert(blocked(
                        goal,
                        work,
                        format!("not_takeable:{}:{codes}", work.task),
                    ));
                }
                board_generated::Next::Assess => {
                    if let Some(judge) = reviewers.get(&work.task) {
                        return Ok(Some(route(
                            "assess",
                            goal,
                            work,
                            Some(judge.clone()),
                            "report waits for its independent consumer assessment",
                        )));
                    }
                    blocked_candidate.get_or_insert(blocked(
                        goal,
                        work,
                        format!("assess_unavailable:{}@{}", work.judge, work.task),
                    ));
                }
                board_generated::Next::Resume if matches!(work.resumes_by, Some(By::Task(_))) => {
                    blocked_candidate.get_or_insert(blocked(
                        goal,
                        work,
                        format!("waits:{}:{}", work.task, work.standing),
                    ));
                }
                board_generated::Next::Resume => {
                    if let Some(owner) = owner() {
                        return Ok(Some(NextWork {
                            why: work.why.clone(),
                            ..route(
                                "resume",
                                goal,
                                work,
                                Some(owner),
                                "waiting work resumes on its recorded condition",
                            )
                        }));
                    }
                    blocked_candidate.get_or_insert(blocked(
                        goal,
                        work,
                        format!("unassigned_resume:{}", work.task),
                    ));
                }
                board_generated::Next::Work => {
                    if let Some(owner) = owner() {
                        return Ok(Some(route(
                            "work",
                            goal,
                            work,
                            Some(owner),
                            "running work is owned by its current session",
                        )));
                    }
                    blocked_candidate.get_or_insert(blocked(
                        goal,
                        work,
                        format!("unassigned_work:{}", work.task),
                    ));
                }
                board_generated::Next::Hold => {
                    let detail = work.step().unwrap_or(&work.standing);
                    blocked_candidate.get_or_insert(blocked(
                        goal,
                        work,
                        format!("hold:{}:{}", work.task, detail),
                    ));
                }
                board_generated::Next::Queue => {
                    let detail = work.step().unwrap_or(&work.standing);
                    blocked_candidate.get_or_insert(blocked(
                        goal,
                        work,
                        format!("queue:{}:{}", work.task, detail),
                    ));
                }
                board_generated::Next::None => {}
            }
        }
    }
    if let Some(work) = blocked_candidate {
        return Ok(Some(work));
    }
    if let Some(work) = create_candidate {
        return Ok(Some(work));
    }
    if let Some(goal) = open_without_work {
        return Ok(Some(NextWork {
            action: "stop",
            mission: Some(goal.mission.clone()),
            task: None,
            title: Some(goal.title.clone()),
            condition: None,
            phase: None,
            actor: None,
            why: None,
            revision: None,
            reason: format!("open_without_work:{}", goal.mission),
        }));
    }
    if !perf.stale
        && perf.level == super::super::types::Level::Attention
        && !perf.summary.trim().is_empty()
    {
        return Ok(Some(NextWork {
            action: "degradation",
            mission: None,
            task: None,
            title: None,
            condition: None,
            phase: None,
            actor: Some("main".into()),
            why: perf.rev.clone(),
            revision: None,
            reason: perf.summary.trim().to_owned(),
        }));
    }
    if let Some(goal) = awaiting_outcome {
        return Ok(Some(NextWork {
            action: "stop",
            mission: Some(goal.mission.clone()),
            task: None,
            title: Some(goal.title.clone()),
            condition: None,
            phase: None,
            actor: None,
            why: None,
            revision: None,
            reason: format!("awaiting_outcome:{}", goal.mission),
        }));
    }
    let closed: Vec<&Goal> = goals.iter().filter(|goal| goal.closed).collect();
    if !closed.is_empty() {
        let met: u64 = closed.iter().map(|goal| goal.met).sum();
        let dropped: u64 = closed.iter().map(|goal| goal.dropped).sum();
        let all = |outcome| closed.iter().all(|goal| goal.outcome == Some(outcome));
        let label = if all(GoalOutcome::Achieved) {
            "achieved"
        } else if all(GoalOutcome::Stopped) {
            "stopped"
        } else {
            "closed"
        };
        let reason = format!(
            "{label}:{} goals,accepted={met},dropped={dropped}",
            closed.len()
        );
        return Ok(Some(NextWork {
            action: "stop",
            mission: None,
            task: None,
            title: None,
            condition: None,
            phase: None,
            actor: None,
            why: None,
            revision: None,
            reason,
        }));
    }
    Ok(None)
}

#[cfg(test)]
#[path = "next_tests.rs"]
mod tests;
