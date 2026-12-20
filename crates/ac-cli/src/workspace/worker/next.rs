use super::super::{
    Result, authority,
    board::{Goal, GoalWork, generated as board_generated},
    lifecycle,
    perf::Perf,
    store,
    types::{Capability, QuestionView, Target, Thread},
};
use crate::journal::{Journal, generated::Phase, types::Task};
use rusqlite::Connection;
use serde::Serialize;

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
impl NextWork {
    pub fn seat_reason(&self) -> String {
        match self.action {
            "stop" => format!("stop:{}", self.reason),
            "degradation" => format!("next_degradation:{}", self.reason),
            _ => format!(
                "next_{}:{}@{}",
                self.action,
                self.task
                    .as_deref()
                    .or(self.mission.as_deref())
                    .unwrap_or("-"),
                self.actor.as_deref().unwrap_or("free")
            ),
        }
    }
}

pub(super) fn idle_reason(
    endpoint: &str,
    key: &std::path::Path,
    db: &Connection,
    main: &str,
    idle: super::seat_idle::Idle,
) -> Result<String> {
    if !matches!(idle, super::seat_idle::Idle::NoReady) {
        return Ok(idle.reason());
    }
    let view = match super::super::client::json_call(endpoint, key, super::seat::STATE, None) {
        Ok(view) => view,
        Err(error) => return Ok(format!("stop:state_unreadable:{error}")),
    };
    if view["next"]["action"] == "create" {
        return Ok(super::next_create::materialize(
            endpoint,
            key,
            db,
            Some(main),
            &view["next"],
        ));
    }
    Ok(seat_reason_of(&view).unwrap_or_else(|| idle.reason()))
}

pub fn board_line_of(view: &serde_json::Value) -> Option<String> {
    let next = view["next"].as_object()?;
    let field = |name: &str| {
        next.get(name)
            .and_then(serde_json::Value::as_str)
            .unwrap_or("-")
    };
    Some(format!(
        "next {} {} {} {} {}",
        field("action"),
        field("task"),
        field("mission"),
        field("actor"),
        field("reason")
    ))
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

fn assess_allowed(
    db: &Connection,
    mains: &lifecycle::Mains,
    task_id: &str,
    task: &Task,
    judge: &str,
) -> bool {
    let consumer = &task.requirements().consumer;
    let reporter = task
        .latest_report
        .as_deref()
        .and_then(|id| task.reports.iter().find(|r| r.id == id))
        .map(|r| r.actor.as_str());
    if !mains.judges(judge, consumer, reporter) {
        return false;
    }
    if judge == "commander" {
        return true;
    }
    if store::load_session(db, judge).is_err() {
        return false;
    }
    authority::find(
        db,
        judge,
        Some(&format!("task:{task_id}")),
        Capability::Assess,
    )
    .ok()
    .flatten()
    .is_some()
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

fn blocked(action: &'static str, mission: &Goal, work: &GoalWork, reason: String) -> NextWork {
    NextWork {
        action,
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

pub fn project<C>(
    db: &Connection,
    journal: &Journal,
    goals: &[Goal],
    threads: &[Thread<C>],
    questions: &[QuestionView],
    perf: &Perf,
    mains: &lifecycle::Mains,
) -> Result<Option<NextWork>> {
    let tasks: Vec<&Task> = journal.tasks.iter().collect();
    let task_by_id = |id: &str| tasks.iter().find(|t| t.id == id).copied();
    let thread_of = |id: &str| {
        threads
            .iter()
            .find(|t| matches!(&t.target, Target::Task { id: task } if task == id && t.id == id))
    };
    let mut ordered: Vec<&Goal> = goals.iter().collect();
    ordered.sort_by(|a, b| a.mission.cmp(&b.mission));
    let mut blocked_candidate: Option<NextWork> = None;
    let mut create_candidate: Option<NextWork> = None;
    let mut open_without_work: Option<&Goal> = None;
    for goal in &ordered {
        if let Some(mission) = journal.missions.iter().find(|m| m.id == goal.mission) {
            let revision = mission.current();
            let tasks: Vec<&Task> = tasks
                .iter()
                .filter(|task| task.mission == goal.mission)
                .copied()
                .collect();
            let covered = |condition: &str| {
                let condition = super::next_create::normalize(condition);
                tasks.iter().any(|task| {
                    let revision = task.requirements();
                    let text = format!("{} {}", revision.title, revision.requirements);
                    let text = super::next_create::normalize(&text);
                    text.contains(&condition)
                })
            };
            if let Some(condition) = super::next_create::numbered_conditions(&revision.intent)
                .into_iter()
                .find(|condition| !covered(condition))
            {
                create_candidate.get_or_insert(NextWork {
                    action: "create",
                    mission: Some(goal.mission.clone()),
                    task: None,
                    title: Some(revision.title.clone()),
                    condition: Some(condition.clone()),
                    phase: None,
                    actor: Some("main".into()),
                    why: Some(format!("revision {}", revision.revision)),
                    revision: Some(revision.revision),
                    reason: format!("goal revision condition has no task: {condition}"),
                });
            }
        }
        if goal.closed {
            continue;
        }
        if goal.work.is_empty() {
            open_without_work.get_or_insert(goal);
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
                blocked_candidate.get_or_insert(blocked("stop", goal, work, reason));
                continue;
            }
            let Some(task) = task_by_id(&work.task) else {
                continue;
            };
            if work.phase == Phase::Running && cost_limited(db, task) {
                blocked_candidate.get_or_insert(blocked(
                    "stop",
                    goal,
                    work,
                    format!("cost_limit:{}", work.task),
                ));
                continue;
            }
            let thread = thread_of(&work.task);
            let turn = board_generated::pulse_turn(goal.closed, work.undecided, work.phase);
            let next = board_generated::turn_next(
                work.held || work.start.is_some(),
                work.queued,
                turn,
                work.phase,
            );
            let no_session = None;
            let session = thread.map(|t| &t.session).unwrap_or(&no_session);
            let who = board_generated::turn_who(
                super::super::perf::automatic(&work.task),
                turn,
                &work.judge,
                session,
            );
            let make = |action: &'static str,
                        actor: Option<String>,
                        why: Option<String>,
                        reason: String| {
                NextWork {
                    action,
                    mission: Some(goal.mission.clone()),
                    task: Some(work.task.clone()),
                    title: Some(work.title.clone()),
                    condition: Some(condition_label(work)),
                    phase: Some(work.phase),
                    actor,
                    why,
                    revision: None,
                    reason,
                }
            };
            match next {
                board_generated::Next::Take => {
                    return Ok(Some(make(
                        "take",
                        who,
                        None,
                        "ready for pickup by the existing seat start/pass path".into(),
                    )));
                }
                board_generated::Next::Assess => {
                    let judge = who.clone().unwrap_or_else(|| work.judge.clone());
                    if assess_allowed(db, mains, &work.task, task, &judge) {
                        return Ok(Some(make(
                            "assess",
                            Some(judge),
                            None,
                            "report waits for its independent consumer assessment".into(),
                        )));
                    }
                    blocked_candidate.get_or_insert(blocked(
                        "stop",
                        goal,
                        work,
                        format!("assess_unavailable:{}@{}", judge, work.task),
                    ));
                }
                board_generated::Next::Resume => {
                    let owner = who
                        .clone()
                        .or_else(|| thread.and_then(|t| t.session.clone()));
                    if let Some(owner) = owner {
                        return Ok(Some(make(
                            "resume",
                            Some(owner),
                            work.why.clone(),
                            "waiting work resumes on its recorded condition".into(),
                        )));
                    }
                    blocked_candidate.get_or_insert(blocked(
                        "stop",
                        goal,
                        work,
                        format!("unassigned_resume:{}", work.task),
                    ));
                }
                board_generated::Next::Work => {
                    let owner = who
                        .clone()
                        .or_else(|| thread.and_then(|t| t.session.clone()));
                    if let Some(owner) = owner {
                        return Ok(Some(make(
                            "work",
                            Some(owner),
                            None,
                            "running work is owned by its current session".into(),
                        )));
                    }
                    blocked_candidate.get_or_insert(blocked(
                        "stop",
                        goal,
                        work,
                        format!("unassigned_work:{}", work.task),
                    ));
                }
                board_generated::Next::Hold => {
                    let detail = work.step().unwrap_or(&work.standing);
                    blocked_candidate.get_or_insert(blocked(
                        "stop",
                        goal,
                        work,
                        format!("hold:{}:{}", work.task, detail),
                    ));
                }
                board_generated::Next::Queue => {
                    let detail = work.step().unwrap_or(&work.standing);
                    blocked_candidate.get_or_insert(blocked(
                        "stop",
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
    let closed: Vec<&Goal> = goals.iter().filter(|goal| goal.closed).collect();
    if !closed.is_empty() {
        let met: u64 = closed.iter().map(|goal| goal.met).sum();
        let dropped: u64 = closed.iter().map(|goal| goal.dropped).sum();
        let reason = if dropped == 0 {
            format!("achieved:{} goals,{} accepted work", closed.len(), met)
        } else if met == 0 {
            format!("stopped:{} goals,{} cancelled work", closed.len(), dropped)
        } else {
            format!(
                "closed:{} goals,accepted={},dropped={}",
                closed.len(),
                met,
                dropped
            )
        };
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
    Ok(None)
}

pub(crate) fn seat_reason_of(view: &serde_json::Value) -> Option<String> {
    let next = &view["next"];
    let action = next["action"].as_str()?;
    let reason = next["reason"].as_str().unwrap_or("");
    Some(match action {
        "stop" => format!("stop:{reason}"),
        "degradation" => format!("next_degradation:{reason}"),
        _ => format!(
            "next_{}:{}@{}",
            action,
            next["task"]
                .as_str()
                .or(next["mission"].as_str())
                .unwrap_or("-"),
            next["actor"].as_str().unwrap_or("free")
        ),
    })
}

#[cfg(test)]
#[path = "next_tests.rs"]
mod tests;
