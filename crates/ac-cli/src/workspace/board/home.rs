use super::{Boards, Goal, generated};
use crate::journal::{generated::Phase, prerequisites::By};
use crate::workspace::{
    brief::Brief,
    delivery::generated::Receiver,
    perf::Installed,
    promises::Promise,
    types::{Condition, Level, Thread, Wip},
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
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub attention: Vec<String>,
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
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub machines: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub requests: Vec<String>,
    pub requests_more: usize,
}

impl Home {
    pub(crate) fn company(
        &mut self,
        goals: &[Goal],
        journal: &crate::journal::Journal,
        machines: &[crate::workspace::worker::machines::Machine],
        mut requests: Vec<String>,
    ) {
        let linux = journal.tasks.iter().filter(|t| {
            let rev = t.requirements();
            t.state.phase == Phase::Ready
                && crate::workspace::worker::seat_policy::requires_linux(
                    &serde_json::json!({"title":rev.title,"requirements":rev.requirements}),
                )
        });
        let linux = linux.count();
        let unplaced = goals
            .iter()
            .flat_map(|g| &g.work)
            .filter(|w| w.phase == Phase::Running)
            .filter(|w| !machines.iter().any(|m| m.names(&w.task)))
            .count();
        self.machines = machines.iter().map(|m| m.activity(linux)).collect();
        if unplaced > 0 {
            let tasks = if unplaced == 1 {
                "task has"
            } else {
                "tasks have"
            };
            self.machines
                .push(format!("{unplaced} running {tasks} no recorded machine"));
        }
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
    installed: Option<&Installed>,
    reviewers: &std::collections::HashMap<String, String>,
) -> Home {
    let task_thread: std::collections::HashMap<&str, _> = threads
        .iter()
        .filter_map(|thread| match &thread.target {
            crate::workspace::types::Target::Task { id } if id == &thread.id => {
                Some((id.as_str(), thread))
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
                    Phase::Waiting
                        if work.resumes_by == Some(By::Member) && work.start.is_none() =>
                    {
                        ready += 1
                    }
                    Phase::Waiting => waiting += 1,
                    Phase::Reported => reported += 1,
                    Phase::Ready => ready += 1,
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
                _ => work.why.as_deref().unwrap_or(&work.standing),
            };
            let state = if starts("Gate failed ·") || starts("Gate not run ·") {
                "verify_failed"
            } else if starts("Queue blocked ·") || starts("Not in the landing queue ·") {
                "queue_blocked"
            } else if work.held || work.start.is_some() {
                "on_hold"
            } else if work.queued {
                "queued"
            } else if work.phase == Phase::Waiting {
                "waiting"
            } else if reported && !reviewers.contains_key(&work.task) {
                reason = super::stops::NO_REVIEWER;
                "waiting"
            } else if let Some(unread) = reason.strip_prefix(super::stops::UNKNOWN) {
                reason = unread;
                "unknown"
            } else if work.why.is_some() {
                "stopped"
            } else {
                continue;
            };
            let turn = turns.get(work.task.as_str());
            let thread = task_thread.get(work.task.as_str());
            let holder = match work.phase {
                Phase::Reported => reviewers.get(&work.task).cloned(),
                Phase::Ready => None,
                _ => match (&work.resumer, &work.resumes_by) {
                    (Some(None), Some(By::Main)) | (None, _) => {
                        thread.and_then(|t| t.session.clone())
                    }
                    (Some(resumer), _) => resumer.clone(),
                },
            };
            let who = turn
                .and_then(|t| t.who.clone())
                .or(holder)
                .filter(|w| !w.is_empty());
            let main = turn.map_or_else(
                || who.as_deref().is_some_and(|w| main == Some(w)),
                |t| t.main,
            );
            blocked.push(HomeBlock {
                mission: goal.mission.clone(),
                goal_title: goal.title.clone(),
                task: work.task.clone(),
                title: work.title.clone(),
                thread: turn
                    .and_then(|t| t.thread.clone())
                    .or_else(|| thread.map(|t| t.id.clone())),
                state,
                reason: shortened(reason),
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
    Home {
        promises,
        recent,
        goals: home_goals,
        blocked,
        stalled: HomeStalled {
            main_missing: main.is_none(),
            main_receiver: None,
            wip_full: wip.full,
            wip_open: wip.open_goals,
            wip_limit: wip.max_open_goals,
            conditions_attention: attention,
            conditions_unknown: unknown,
            conditions_board,
            attention: conditions
                .iter()
                .filter(|c| c.level == Level::Attention)
                .take(3)
                .map(|c| format!("{} · {}", c.subject, c.summary))
                .collect(),
        },
        installed: installed.map(|i| HomeInstalled {
            rev: i.rev.clone(),
            confirmed: i.confirmed,
        }),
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
