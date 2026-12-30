use super::{Boards, Goal, generated};
use crate::board::{
    brief::Brief,
    delivery::generated::Receiver,
    promises::Promise,
    types::{Condition, Level, Thread},
    wip::Wip,
};
use crate::journal::{generated::Phase, prerequisites::By};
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
    pub undecided: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check: Option<crate::board::schedule::GoalCheck>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HomeBlock {
    pub mission: String,
    pub task: String,
    pub title: String,
    pub thread: Option<String>,
    pub state: &'static str,
    pub reason: String,
    #[serde(flatten)]
    pub holder: super::Holder,
    pub since: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dated_by: Option<generated::Since>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stopped: Option<String>,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub external_contributions: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub attention: Vec<String>,
}

/// The commander's home facts selected from the same derived rows every other board read uses.
/// Decisions, questions and threads stay in the existing view fields consumed by the same page.
#[derive(Debug, Clone, Serialize)]
pub struct Home {
    pub promises: Vec<HomePromise>,
    pub goals: Vec<HomeGoal>,
    pub blocked: Vec<HomeBlock>,
    pub stalled: HomeStalled,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub machines: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub requests: Vec<String>,
    pub requests_more: usize,
}

impl Home {
    pub fn checks(&mut self, read: Vec<HomeGoal>) {
        for from in read {
            if let Some(goal) = self.goals.iter_mut().find(|g| g.mission == from.mission) {
                goal.check = from.check;
            }
        }
    }

    pub fn company(&mut self, machines: Vec<String>, mut requests: Vec<String>) {
        self.machines = machines;
        self.requests_more = requests.len().saturating_sub(12);
        requests.truncate(12);
        self.requests = requests;
    }
}

fn shortened(reason: &str) -> String {
    match reason.char_indices().nth(180) {
        Some((cut, _)) => format!("{}…", reason[..cut].trim_end()),
        None => reason.to_owned(),
    }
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
    threads: &[Thread],
    promises: &[Promise],
    conditions: &[Condition],
    boards: &Boards,
    main: Option<&str>,
    wip: &Wip,
    reviewers: &std::collections::HashMap<String, String>,
) -> Home {
    let task_thread = super::waiting::own_threads(threads);
    let cards: Vec<&Goal> = goals
        .iter()
        .filter(|goal| {
            let asked = goal.work.iter().any(|w| w.undecided);
            !generated::settled(goal.closed, asked)
        })
        .collect();
    let mut home_goals = Vec::new();
    let mut blocked = Vec::new();
    for goal in &cards {
        let (mut open, mut working, mut ready, mut reported, mut waiting, mut held, mut queued) =
            (0u64, 0u64, 0u64, 0u64, 0u64, 0u64, 0u64);
        let mut undecided = 0u64;
        for work in &goal.work {
            if matches!(work.phase, Phase::Accepted | Phase::Cancelled) {
                continue;
            }
            open += 1;
            let unread = (work.phase == Phase::Ready || work.resumes_by == Some(By::Member))
                && (work.start.as_ref().is_some_and(|s| s.kind == "unread")
                    || work
                        .why
                        .as_deref()
                        .is_some_and(|w| w.starts_with(crate::board::delivery::UNKNOWN)));
            if work.undecided {
                undecided += 1;
            } else if work.held || (work.phase == Phase::Ready && work.start.is_some() && !unread) {
                held += 1;
            } else if work.queued {
                queued += 1;
            } else {
                match work.phase {
                    Phase::Waiting
                        if work.resumes_by == Some(By::Member)
                            && (work.start.is_none() || unread) =>
                    {
                        ready += 1
                    }
                    Phase::Waiting => waiting += 1,
                    Phase::Reported => reported += 1,
                    Phase::Ready if work.why.is_none() || unread => ready += 1,
                    Phase::Ready => {}
                    _ => working += 1,
                }
            }
            let offered = work.resumes_by == Some(By::Member) && work.start.is_none();
            if work.undecided || offered {
                continue;
            }
            let reported = work.phase == Phase::Reported;
            let starts = |prefix: &str| reported && work.standing.starts_with(prefix);
            let mut reason = match (&work.start, &work.resumes_by) {
                (Some(start), Some(By::Member)) => start.grounds.as_str(),
                (Some(start), _) if unread => start.grounds.as_str(),
                _ => work.why.as_deref().unwrap_or(&work.standing),
            };
            let state = if starts("Gate failed ·") || starts("Gate not run ·") {
                "verify_failed"
            } else if starts("Queue blocked ·") || starts("Not in the landing queue ·") {
                "queue_blocked"
            } else if unread && !work.held {
                reason = reason
                    .strip_prefix(crate::board::delivery::UNKNOWN)
                    .unwrap_or(reason);
                "unread"
            } else if work.held || work.start.is_some() {
                "on_hold"
            } else if work.queued {
                "queued"
            } else if work.phase == Phase::Waiting {
                "waiting"
            } else if reported && !reviewers.contains_key(&work.task) {
                reason = super::stops::NO_REVIEWER;
                "waiting"
            } else if let Some(unread) = reason.strip_prefix(crate::board::delivery::UNKNOWN) {
                reason = unread;
                "unknown"
            } else if work.why.is_some() {
                "stopped"
            } else {
                continue;
            };
            let holder = work.holder.clone().unwrap_or_default();
            blocked.push(HomeBlock {
                mission: goal.mission.clone(),
                task: work.task.clone(),
                title: work.title.clone(),
                thread: task_thread.get(work.task.as_str()).map(|t| t.id.clone()),
                state,
                reason: shortened(reason),
                holder,
                since: work.since.clone(),
                dated_by: work.dated_by,
                stopped: work.stopped.clone(),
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
            undecided,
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
    let at = |level| conditions.iter().filter(move |c| c.level == level);
    let conditions_board = boards
        .list
        .iter()
        .find(|b| b.kind == "area" && !b.readings.is_empty())
        .map(|b| b.key.clone());
    Home {
        promises,
        goals: home_goals,
        blocked,
        stalled: HomeStalled {
            main_missing: main.is_none(),
            main_receiver: None,
            wip_full: wip.full,
            wip_open: wip.open_goals,
            wip_limit: wip.max_open_goals,
            conditions_attention: at(Level::Attention).count() as u64,
            conditions_unknown: at(Level::Unknown).count() as u64,
            conditions_board,
            external_contributions: conditions
                .iter()
                .any(|condition| {
                    condition.subject == "Integration PR lifecycle"
                        && condition
                            .summary
                            .contains("External contributions monitor unknown")
                })
                .then(|| "Status unknown".to_owned())
                .or_else(|| {
                    conditions
                        .iter()
                        .filter(|condition| {
                            condition.subject == "External contributions"
                                && condition.level != Level::Ok
                        })
                        .min_by_key(|condition| {
                            if condition.level == Level::Unknown {
                                0
                            } else {
                                1
                            }
                        })
                        .map(|condition| {
                            if condition.level == Level::Unknown {
                                "Status unknown".to_owned()
                            } else {
                                condition.summary.clone()
                            }
                        })
                }),
            attention: at(Level::Attention)
                .take(3)
                .map(|c| format!("{} · {}", c.subject, c.summary))
                .collect(),
        },
        machines: vec![],
        requests: vec![],
        requests_more: 0,
    }
}

pub fn stuck(brief: &Brief) -> Option<HomeMainReceiver> {
    let main_pending: u64 = brief
        .waiting_delivery
        .iter()
        .filter_map(|p| p["count"].as_u64())
        .sum();
    brief.main_receiver.as_ref().and_then(|r| {
        (main_pending > 0 && r.blocked).then(|| HomeMainReceiver {
            session: r.session.clone(),
            receiver: r.receiver,
            label: r.label.clone(),
            detail: r.detail.clone(),
            action: r.action.clone(),
            pending: main_pending,
            observed_at: r.observed_at.clone(),
        })
    })
}

#[cfg(test)]
#[path = "home_tests.rs"]
mod tests;
