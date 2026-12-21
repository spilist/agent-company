use super::super::{
    Result, authority,
    board::{Goal, GoalWork, generated as board_generated},
    lifecycle,
    perf::Perf,
    types::{Capability, QuestionView, Target, Thread},
};
use crate::journal::{
    Journal,
    generated::Phase,
    types::{Mission, MissionRevision, Task},
};
use rusqlite::{Connection, OptionalExtension};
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
/// One numbered condition of a goal's latest revision that no task covers, with what opening it as
/// work needs: the goal's interpretation thread and its current basis, read in the same snapshot.
/// The request key is fixed by goal, revision and condition, so every observer opens it once.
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

/// The latest-revision conditions of goals whose work is exhausted that no task covers, in
/// mission order. A goal qualifies once it has work and all of it is accepted or cancelled, with no
/// undecided work, no unanswered question on the goal and no later amendment of the message its
/// latest revision cites; a goal without work, or with work still open, stays main's to plan.
/// A task whose text holds a condition covers that condition; a task worded otherwise covers every
/// condition of each goal revision it was planned against, so a condition main already planned in
/// its own words is not reopened while a task opened for one condition hides no other.
pub(super) fn uncovered_conditions<'a, C>(
    journal: &'a Journal,
    goals: &[Goal],
    threads: &[Thread<C>],
    questions: &[QuestionView],
) -> Vec<(&'a Mission, &'a MissionRevision, String)> {
    use super::next_create::{normalize, numbered_conditions};
    let mut ordered: Vec<&Goal> = goals.iter().collect();
    ordered.sort_by(|a, b| a.mission.cmp(&b.mission));
    let mut found = Vec::new();
    for goal in ordered {
        if !goal.closed
            || goal.work.iter().any(|work| work.undecided)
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
        let tasks: Vec<&Task> = journal
            .tasks
            .iter()
            .filter(|t| t.mission == goal.mission)
            .collect();
        let covered = coverage(mission, &tasks);
        if let Some(condition) = numbered_conditions(&latest.intent)
            .into_iter()
            .find(|condition| !covered(&normalize(condition)))
        {
            found.push((mission, latest, condition));
        }
    }
    found
}

/// Whether a normalized condition of `mission` is covered by one of its `tasks`: quoted in a task's
/// title or requirements, or held by a goal revision a task worded otherwise was planned against.
pub(super) fn coverage<'a>(mission: &'a Mission, tasks: &[&Task]) -> impl Fn(&str) -> bool + 'a {
    use super::next_create::{normalize, numbered_conditions};
    let conditions_of = |number: u64| -> Vec<String> {
        mission
            .revisions
            .iter()
            .filter(|revision| revision.revision == number)
            .flat_map(|revision| numbered_conditions(&revision.intent))
            .map(|condition| normalize(&condition))
            .collect()
    };
    let mut texts = Vec::new();
    let mut planned = std::collections::HashSet::new();
    for task in tasks {
        let latest = task.requirements();
        let text = normalize(&format!("{} {}", latest.title, latest.requirements));
        let mut numbers: Vec<u64> = task.revisions.iter().map(|r| r.mission_revision).collect();
        numbers.dedup();
        for number in numbers {
            let held = conditions_of(number);
            if !held.iter().any(|condition| text.contains(condition)) {
                planned.extend(held);
            }
        }
        texts.push(text);
    }
    move |condition: &str| {
        planned.contains(condition) || texts.iter().any(|t| t.contains(condition))
    }
}

/// Refuses opening a goal condition as work when, at commit, a task of the goal already covers
/// it: another planner may have opened it after the reader's snapshot, which neither changes the
/// goal revision nor the thread basis the request carries.
pub fn open_once(db: &Connection, mission: &str, requirements: &str) -> Result<()> {
    let Some(condition) = requirements.strip_prefix("1. ") else {
        return Ok(());
    };
    let mission: Mission =
        crate::journal::store::load(db, "SELECT document FROM missions WHERE id=?1", mission)?;
    let tasks: Vec<Task> = crate::journal::store::query(
        db,
        "SELECT document FROM tasks WHERE json_extract(document,'$.mission')=?1",
        [&mission.id],
    )?;
    let tasks: Vec<&Task> = tasks.iter().collect();
    if coverage(&mission, &tasks)(&super::next_create::normalize(condition)) {
        return Err("The goal condition is already covered by a task".into());
    }
    Ok(())
}

fn goal_question<C>(mission: &str, threads: &[Thread<C>], questions: &[QuestionView]) -> bool {
    let goal = Target::Mission {
        id: mission.to_owned(),
    };
    questions.iter().any(|q| {
        board_generated::unsettled(q.state)
            && (q.question.affects.contains(&goal)
                || threads
                    .iter()
                    .any(|t| t.id == q.question.thread && t.target == goal))
    })
}

/// The first uncovered condition the viewer may open as work (`create` on the goal; every
/// condition for an unnamed viewer) whose goal has an interpretation thread to open it on.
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
        // `work` needs `create` on the goal and on the target of the thread it is opened from.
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
        let digest = crate::storage::digest(
            format!("{}:{}:{condition}", mission.id, revision.revision).as_bytes(),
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

/// The board's text lines for the next step and for a goal condition no task covers yet.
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
    for goal in &ordered {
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
                        "ready for a member with work authority to take".into(),
                    )));
                }
                board_generated::Next::Assess => {
                    // The same authority-aware reviewer the goal's pulse names, or none.
                    if let Some(judge) = reviewers.get(&work.task) {
                        return Ok(Some(make(
                            "assess",
                            Some(judge.clone()),
                            None,
                            "report waits for its independent consumer assessment".into(),
                        )));
                    }
                    blocked_candidate.get_or_insert(blocked(
                        "stop",
                        goal,
                        work,
                        format!("assess_unavailable:{}@{}", work.judge, work.task),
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
    // With nothing to take, resume or open, a fresh measured degradation is the next work.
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
    Ok(None)
}

#[cfg(test)]
#[path = "next_tests.rs"]
mod tests;
