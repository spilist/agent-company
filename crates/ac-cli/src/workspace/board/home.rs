use super::{Boards, Goal, ThreadView, generated};
use crate::journal::{generated::Phase, prerequisites::By};
use crate::workspace::{
    brief::Brief,
    delivery::generated::Receiver,
    perf::Installed,
    promises::Promise,
    types::{Condition, Level, Wip},
};
use serde::Serialize;

/// The bounded row the phone home shows for an open promise. No closed promise, source digest,
/// evidence, outcome or comment history is copied.
#[derive(Debug, Clone, Serialize)]
pub struct HomePromise {
    pub id: String,
    pub thread: String,
    pub actor: String,
    pub body: String,
    pub deadline: String,
    pub overdue: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct HomeResult {
    pub mission: String,
    pub task: String,
    pub title: String,
    pub thread: Option<String>,
    pub at: Option<String>,
    pub by: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HomeGoal {
    pub mission: String,
    pub repository: String,
    pub title: String,
    pub closed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<crate::journal::GoalOutcome>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub awaiting_outcome: bool,
    pub met: u64,
    pub total: u64,
    pub last: Option<HomeResult>,
    pub latest_known: bool,
    pub open: u64,
    pub working: u64,
    pub ready: u64,
    pub reported: u64,
    pub waiting: u64,
    pub held: u64,
    pub queued: u64,
    pub more: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check: Option<crate::workspace::schedule::GoalCheck>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HomeBlock {
    pub mission: String,
    pub goal_title: String,
    pub task: String,
    pub title: String,
    pub thread: Option<String>,
    /// `on_hold`, `queued` or `waiting`.
    pub state: &'static str,
    pub reason: String,
    pub who: Option<String>,
    pub main: bool,
    pub former: bool,
    pub since: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HomeMainReceiver {
    pub session: String,
    pub receiver: Receiver,
    pub label: String,
    pub detail: String,
    pub action: String,
    pub pending: u64,
    pub observed_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct HomeStalled {
    pub main_missing: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub main_receiver: Option<HomeMainReceiver>,
    pub wip_full: bool,
    pub wip_open: u64,
    pub wip_limit: u64,
    pub conditions_attention: u64,
    pub conditions_unknown: u64,
    pub conditions_board: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HomeInstalled {
    pub rev: String,
    pub confirmed: bool,
}

/// The commander's home facts selected from the same derived rows every other board read uses.
/// Decisions, questions and threads stay in the existing view fields consumed by the same page.
#[derive(Debug, Clone, Serialize)]
pub struct Home {
    pub promises: Vec<HomePromise>,
    pub recent: Option<HomeResult>,
    pub goals: Vec<HomeGoal>,
    pub blocked: Vec<HomeBlock>,
    pub stalled: HomeStalled,
    pub installed: Option<HomeInstalled>,
}

fn result(mission: &str, last: &super::PulseResult) -> HomeResult {
    HomeResult {
        mission: mission.to_owned(),
        task: last.task.clone(),
        title: last.title.clone(),
        thread: last.thread.clone(),
        at: last.at.clone(),
        by: last.by.clone(),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn home(
    goals: &[Goal],
    threads: &[ThreadView],
    promises: &[Promise],
    conditions: &[Condition],
    boards: &Boards,
    brief: &Brief,
    wip: &Wip,
    installed: Option<&Installed>,
) -> Home {
    let task_thread: std::collections::HashMap<&str, &str> = threads
        .iter()
        .filter_map(|view| match &view.thread.target {
            crate::workspace::types::Target::Task { id } if id == &view.thread.id => {
                Some((id.as_str(), view.thread.id.as_str()))
            }
            _ => None,
        })
        .collect();
    let task_session: std::collections::HashMap<&str, &str> = threads
        .iter()
        .filter_map(|view| match &view.thread.target {
            crate::workspace::types::Target::Task { id } if id == &view.thread.id => {
                Some((id.as_str(), view.thread.session.as_deref()?))
            }
            _ => None,
        })
        .collect();
    let cards: Vec<&Goal> = goals
        .iter()
        .filter(|goal| {
            let asked = goal.work.iter().any(|w| w.undecided);
            !generated::settled(goal.closed, asked)
        })
        .collect();
    // The newest accepted result is a company fact even when that acceptance closed its goal.
    let mut recent: Option<HomeResult> = None;
    for goal in goals {
        let Some(last) = goal
            .pulse
            .last
            .as_ref()
            .map(|last| result(&goal.mission, last))
        else {
            continue;
        };
        let newer = last.at.is_some()
            && recent
                .as_ref()
                .and_then(|r| r.at.as_ref())
                .is_none_or(|at| last.at.as_ref().is_some_and(|new| new > at));
        if newer || (recent.is_none() && last.at.is_none()) {
            recent = Some(last);
        }
    }
    let mut home_goals = Vec::new();
    let mut blocked = Vec::new();
    for goal in &cards {
        let turns: std::collections::HashMap<&str, &super::PulseTurn> = goal
            .pulse
            .turns
            .iter()
            .map(|turn| (turn.task.as_str(), turn))
            .collect();
        let (mut open, mut working, mut ready, mut reported, mut waiting, mut held, mut queued) =
            (0u64, 0u64, 0u64, 0u64, 0u64, 0u64, 0u64);
        for work in &goal.work {
            if matches!(work.phase, Phase::Accepted | Phase::Cancelled) {
                continue;
            }
            open += 1;
            if work.held {
                held += 1;
            } else if work.queued {
                queued += 1;
            } else {
                match work.phase {
                    Phase::Waiting if work.resumes_by == Some(By::Member) => ready += 1,
                    Phase::Waiting => waiting += 1,
                    Phase::Reported => reported += 1,
                    Phase::Ready => ready += 1,
                    _ => working += 1,
                }
            }
            let gate_failed = work.phase == Phase::Reported
                && (work.standing.starts_with("Gate failed ·")
                    || work.standing.starts_with("Gate not run ·")
                    || work.standing.starts_with("Queue blocked ·"));
            if work.undecided
                || work.resumes_by == Some(By::Member)
                || !(work.held || work.queued || work.phase == Phase::Waiting || gate_failed)
            {
                continue;
            }
            let turn = turns.get(work.task.as_str());
            let state = if gate_failed {
                if work.standing.starts_with("Queue blocked") {
                    "queue_blocked"
                } else {
                    "verify_failed"
                }
            } else if work.held {
                "on_hold"
            } else if work.queued {
                "queued"
            } else {
                "waiting"
            };
            // Rows beyond the four pulse turns still name a holder when a record does: a queued
            // publication or held report awaits its judge, and a waiting task its conversation's
            // worker. Held ready work has no named holder and reads as waiting for a worker.
            let fallback = match state {
                "waiting" => work.resumer.clone().unwrap_or_else(|| {
                    task_session
                        .get(work.task.as_str())
                        .map(|s| (*s).to_owned())
                }),
                "queued" => Some(work.judge.clone()),
                "on_hold" if work.phase == Phase::Reported => Some(work.judge.clone()),
                "verify_failed" | "queue_blocked" => Some(work.judge.clone()),
                _ => None,
            };
            let who = turn
                .and_then(|t| t.who.clone())
                .or(fallback)
                .filter(|w| !w.is_empty());
            let main = turn.map_or_else(
                || {
                    who.as_deref()
                        .is_some_and(|w| brief.main_session.as_deref() == Some(w))
                },
                |t| t.main,
            );
            blocked.push(HomeBlock {
                mission: goal.mission.clone(),
                goal_title: goal.title.clone(),
                task: work.task.clone(),
                title: work.title.clone(),
                thread: turn
                    .and_then(|t| t.thread.clone())
                    .or_else(|| task_thread.get(work.task.as_str()).map(|s| (*s).to_owned())),
                state,
                reason: if gate_failed || work.resumes_by.is_some() {
                    work.standing.clone()
                } else {
                    String::new()
                },
                who,
                main,
                former: turn.is_some_and(|t| t.former),
                since: turn
                    .and_then(|t| t.since.clone())
                    .or_else(|| work.since.clone()),
            });
        }
        let last = goal
            .pulse
            .last
            .as_ref()
            .map(|last| result(&goal.mission, last));
        home_goals.push(HomeGoal {
            mission: goal.mission.clone(),
            repository: goal.repository.clone(),
            title: goal.title.clone(),
            closed: goal.closed,
            outcome: goal.outcome,
            awaiting_outcome: goal.awaiting_outcome,
            met: goal.pulse.met,
            total: goal.pulse.total,
            last,
            latest_known: goal.pulse.latest_known,
            open,
            working,
            ready,
            reported,
            waiting,
            held,
            queued,
            more: goal.pulse.more,
            check: None,
        });
    }
    let mut promises: Vec<_> = promises
        .iter()
        .filter(|p| p.status == "open")
        .map(|p| HomePromise {
            id: p.id.clone(),
            thread: p.thread.clone(),
            actor: p.actor.clone(),
            body: p.body.clone(),
            deadline: p.deadline.clone(),
            overdue: p.overdue,
        })
        .collect();
    promises.sort_by(|a, b| {
        b.overdue
            .cmp(&a.overdue)
            .then_with(|| a.deadline.cmp(&b.deadline))
    });
    let attention = conditions
        .iter()
        .filter(|c| c.level == Level::Attention)
        .count() as u64;
    let unknown = conditions
        .iter()
        .filter(|c| c.level == Level::Unknown)
        .count() as u64;
    let conditions_board = boards
        .list
        .iter()
        .find(|b| b.kind == "area" && !b.readings.is_empty())
        .map(|b| b.key.clone());
    let main_pending: u64 = brief
        .waiting_delivery
        .iter()
        .filter_map(|p| p["count"].as_u64())
        .sum();
    let main_receiver = brief.main_receiver.as_ref().and_then(|r| {
        (main_pending > 0 && r.blocked).then(|| HomeMainReceiver {
            session: r.session.clone(),
            receiver: r.receiver,
            label: r.label.clone(),
            detail: r.detail.clone(),
            action: r.action.clone(),
            pending: main_pending,
            observed_at: r.observed_at.clone(),
        })
    });
    Home {
        promises,
        recent,
        goals: home_goals,
        blocked,
        stalled: HomeStalled {
            main_missing: brief.main_session.is_none(),
            main_receiver,
            wip_full: wip.full,
            wip_open: wip.open_goals,
            wip_limit: wip.max_open_goals,
            conditions_attention: attention,
            conditions_unknown: unknown,
            conditions_board,
        },
        installed: installed.map(|i| HomeInstalled {
            rev: i.rev.clone(),
            confirmed: i.confirmed,
        }),
    }
}

#[cfg(test)]
#[path = "home_tests.rs"]
mod tests;
