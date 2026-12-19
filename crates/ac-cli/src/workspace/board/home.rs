use super::{Boards, Goal, ThreadView, generated};
use crate::journal::generated::Phase;
use crate::workspace::{
    brief::Brief,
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
    pub met: u64,
    pub total: u64,
    pub last: Option<HomeResult>,
    pub latest_known: bool,
    pub open: u64,
    pub moving: u64,
    pub waiting: u64,
    pub held: u64,
    pub queued: u64,
    pub more: u64,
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
    pub who: Option<String>,
    pub main: bool,
    pub former: bool,
    pub since: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HomeStalled {
    pub main_missing: bool,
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
        let (mut open, mut moving, mut waiting, mut held, mut queued) =
            (0u64, 0u64, 0u64, 0u64, 0u64);
        for work in &goal.work {
            if matches!(work.phase, Phase::Accepted | Phase::Cancelled) {
                continue;
            }
            open += 1;
            if work.held {
                held += 1;
            } else if work.queued {
                queued += 1;
            } else if work.phase == Phase::Waiting {
                waiting += 1;
            } else {
                moving += 1;
            }
            if work.undecided || !(work.held || work.queued || work.phase == Phase::Waiting) {
                continue;
            }
            let turn = turns.get(work.task.as_str());
            let state = if work.held {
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
                "waiting" => task_session
                    .get(work.task.as_str())
                    .map(|s| (*s).to_owned()),
                "queued" => Some(work.judge.clone()),
                "on_hold" if work.phase == Phase::Reported => Some(work.judge.clone()),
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
            met: goal.pulse.met,
            total: goal.pulse.total,
            last,
            latest_known: goal.pulse.latest_known,
            open,
            moving,
            waiting,
            held,
            queued,
            more: goal.pulse.more,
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
            main_missing: brief.main_session.is_none(),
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
mod tests {
    use super::*;
    use crate::workspace::{brief::Brief, types::Wip};

    fn pulse(last: Option<super::super::PulseResult>) -> super::super::Pulse {
        super::super::Pulse {
            pending_answers: vec![],
            met: u64::from(last.is_some()),
            total: u64::from(last.is_some()),
            last,
            latest_known: true,
            turns: vec![],
            more: 0,
        }
    }

    fn accepted(mission: &str, title: &str, closed: bool, result_title: &str, at: &str) -> Goal {
        Goal {
            area: None,
            mission: mission.to_owned(),
            repository: "ac".to_owned(),
            title: title.to_owned(),
            closed,
            met: 1,
            dropped: 0,
            untouched: false,
            work: vec![],
            pulse: pulse(Some(super::super::PulseResult {
                task: format!("task-{mission}"),
                title: result_title.to_owned(),
                thread: Some(format!("thread-{mission}")),
                at: Some(at.to_owned()),
                by: Some("worker".to_owned()),
            })),
        }
    }

    fn work(
        task: &str,
        title: &str,
        judge: &str,
        phase: Phase,
        held: bool,
        queued: bool,
    ) -> super::super::GoalWork {
        super::super::GoalWork {
            task: task.to_owned(),
            repository: "ac".to_owned(),
            title: title.to_owned(),
            judge: judge.to_owned(),
            phase,
            label: String::new(),
            standing: String::new(),
            queued,
            held,
            undecided: false,
            conditions: vec![],
            accepted: None,
            since: Some("2026-12-19T00:00:00Z".to_owned()),
            why: None,
            start: None,
        }
    }

    fn context() -> (Boards, Brief, Wip) {
        let boards = Boards {
            list: vec![],
            no_area: super::super::NoArea {
                goals: 0,
                threads: 0,
            },
        };
        let brief = Brief {
            possible_answers: vec![],
            main_session: Some("main".into()),
            instructions: vec![],
            superseded_texts: vec![],
            open_work: vec![],
            open_promises: vec![],
            waiting_delivery: vec![],
            waiting_tasks: vec![],
        };
        let wip = Wip {
            max_open_goals: 5,
            open_goals: 1,
            full: false,
        };
        (boards, brief, wip)
    }

    #[test]
    fn recent_keeps_the_newest_accepted_result_after_its_goal_closes() {
        let goals = vec![
            accepted(
                "closed-goal",
                "Closed goal",
                true,
                "Closed goal accepted result",
                "2026-12-19T01:00:00Z",
            ),
            accepted(
                "open-goal",
                "Open goal",
                false,
                "Older open accepted result",
                "2026-12-18T20:00:00Z",
            ),
        ];
        let (boards, brief, wip) = context();
        let view = home(&goals, &[], &[], &[], &boards, &brief, &wip, None);
        let recent = view.recent.as_ref().expect("newest accepted result");
        assert_eq!(recent.mission, "closed-goal");
        assert_eq!(recent.title, "Closed goal accepted result");
        assert_eq!(recent.thread.as_deref(), Some("thread-closed-goal"));
        assert_eq!(recent.at.as_deref(), Some("2026-12-19T01:00:00Z"));
        assert_eq!(view.goals.len(), 1);
        assert_eq!(view.goals[0].mission, "open-goal");
    }

    #[test]
    fn blocked_rows_beyond_pulse_turns_still_name_the_holder_from_their_record() {
        let goal = Goal {
            area: None,
            mission: "goal".into(),
            repository: "ac".into(),
            title: "Goal".into(),
            closed: false,
            met: 0,
            dropped: 0,
            untouched: false,
            work: vec![
                work(
                    "queued",
                    "Queued report",
                    "judge-a",
                    Phase::Reported,
                    false,
                    true,
                ),
                work(
                    "held-report",
                    "Held report",
                    "judge-a",
                    Phase::Reported,
                    true,
                    false,
                ),
                work(
                    "held-ready",
                    "Held ready work",
                    "judge-a",
                    Phase::Ready,
                    true,
                    false,
                ),
            ],
            pulse: pulse(None),
        };
        let (boards, brief, wip) = context();
        let view = home(&[goal], &[], &[], &[], &boards, &brief, &wip, None);
        let row = |task: &str| view.blocked.iter().find(|row| row.task == task).unwrap();
        assert_eq!(row("queued").state, "queued");
        assert_eq!(row("queued").who.as_deref(), Some("judge-a"));
        assert_eq!(row("held-report").state, "on_hold");
        assert_eq!(row("held-report").who.as_deref(), Some("judge-a"));
        assert_eq!(row("held-ready").state, "on_hold");
        assert_eq!(row("held-ready").who, None);
    }
}
