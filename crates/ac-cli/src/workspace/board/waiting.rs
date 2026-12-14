use super::{
    Acceptance, Decision, Goal, Pulse, PulseResult, PulseTurn, ThreadView, generated,
    generated::{Since, Turn, WaitRole, wait_role},
};
use crate::journal::{Journal, generated::Phase, types::Verdict};
use crate::workspace::{
    task_time::timestamp,
    types::{CommissionView, Target, Thread},
};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

/// The first screen's next actors. Conversations covered by Decisions or a
/// task wait get no second row. A judge can differ from the assigned worker.
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Wait {
    Needs {
        thread: String,
        session: Option<String>,
    },
    Work {
        mission: String,
        task: String,
        thread: Option<String>,
        session: Option<String>,
        title: String,
        phase: Phase,
        standing: String,
        /// When the current turn began (Lean `turnSince`); none when no record dates it.
        since: Option<String>,
        /// The resume condition a waiting task's latest report names.
        why: Option<String>,
        /// Whether its goal's pulse draws this task, so a screen that draws that goal need not.
        pulsed: bool,
    },
}

pub fn waiting(
    goals: &[Goal],
    threads: &[ThreadView],
    decisions: &[Decision],
    viewer: Option<&str>,
    inbox: bool,
) -> Vec<Wait> {
    let mut covered: HashSet<_> = decisions.iter().map(|d| d.thread.as_str()).collect();
    let by_task: HashMap<_, _> = threads
        .iter()
        .filter_map(|t| match &t.thread.target {
            // Only the original task conversation owns routing.
            Target::Task { id } if *id == t.thread.id => Some((id, &t.thread)),
            _ => None,
        })
        .collect();
    let mut work = Vec::new();
    for goal in goals {
        for task in &goal.work {
            let thread = by_task.get(&task.task);
            if inbox && thread.is_none() {
                continue;
            }
            let session = match wait_role(goal.closed, task.undecided, task.phase) {
                WaitRole::Judge => Some(task.judge.clone()),
                WaitRole::Session => thread.and_then(|t| t.session.clone()),
                WaitRole::OmitRow => continue,
            };
            covered.insert(&task.task);
            work.push(Wait::Work {
                mission: goal.mission.clone(),
                task: task.task.clone(),
                thread: thread.map(|t| t.id.clone()),
                session,
                title: task.title.clone(),
                phase: task.phase,
                standing: task.standing.clone(),
                since: task.since.clone(),
                why: task.why.clone(),
                pulsed: goal.pulse.turns.iter().any(|t| t.task == task.task),
            });
        }
    }
    threads
        .iter()
        .filter(|t| {
            t.status.needs_me
                && !covered.contains(t.thread.id.as_str())
                && !matches!(&t.thread.target, Target::Task {id} if covered.contains(id.as_str()))
        })
        .map(|t| Wait::Needs {
            thread: t.thread.id.clone(),
            session: viewer.map(str::to_owned),
        })
        .chain(work)
        .collect()
}

/// Fills each goal's pulse, and each task's `since` and `why`, for every viewer alike: whose turn
/// each task is (Lean `pulseTurn`, who by `turnWho`), what comes next (`turnNext`), the record that
/// dates the turn (`turnSince`, `reopenedAt`), oldest first (`pulseBefore`) up to `pulseShown`,
/// and the goal's first acceptance in `acceptedRank` order. A session that held the main commission
/// and is not among the current mains is a former main (`formerMain`).
pub fn pulse(
    goals: &mut [Goal],
    threads: &[Thread],
    journal: &Journal,
    commissions: &[CommissionView],
) {
    let (mut held, mut live) = (HashSet::new(), HashSet::new());
    for c in commissions.iter().filter(|c| c.commission.role == "main") {
        let sessions = c
            .commission
            .sessions
            .iter()
            .chain(c.session.iter())
            .cloned();
        if c.revoked_at.is_none() {
            live.extend(sessions.clone());
        }
        held.extend(sessions);
    }
    let by_task: HashMap<_, _> = threads
        .iter()
        .filter_map(|t| match &t.target {
            Target::Task { id } if *id == t.id => Some((id.as_str(), t)),
            _ => None,
        })
        .collect();
    let records: HashMap<_, _> = journal.tasks.iter().map(|t| (t.id.as_str(), t)).collect();
    // Milliseconds since the epoch, as the Lean rules compare them; an unreadable time is undated.
    let unix = |at: &Option<String>| {
        at.as_deref()
            .and_then(timestamp)
            .and_then(|t| u64::try_from(t.unix_timestamp_nanos() / 1_000_000).ok())
    };
    for goal in goals {
        let mut turns: Vec<PulseTurn> = Vec::new();
        let mut last: Option<PulseResult> = None;
        let mut dated = 0;
        let mut latest_time = None;
        for work in &mut goal.work {
            let thread = by_task.get(work.task.as_str());
            let record = records.get(work.task.as_str());
            // The consumer's acceptance of the report the task stands on (Lean `datesAcceptance`).
            work.accepted = record.and_then(|task| {
                let a = task.assessments.iter().rev().find(|a| {
                    generated::dates_acceptance(
                        task.state.phase == Phase::Accepted,
                        a.verdict == Verdict::Accept,
                        task.latest_report.as_deref() == Some(a.report.as_str()),
                    )
                })?;
                Some(Acceptance {
                    at: a.recorded_at.clone(),
                    by: a.consumer.clone(),
                })
            });
            if work.phase == Phase::Accepted {
                let at = work.accepted.as_ref().map(|a| a.at.clone());
                let time = unix(&at);
                dated += u64::from(time.is_some());
                if last.is_none() || generated::accepted_before(time, latest_time) {
                    latest_time = time;
                    last = Some(PulseResult {
                        task: work.task.clone(),
                        title: work.title.clone(),
                        thread: thread.map(|t| t.id.clone()),
                        by: work.accepted.as_ref().map(|a| a.by.clone()),
                        at: at.filter(|_| time.is_some()),
                    });
                }
            }
            let turn = generated::pulse_turn(goal.closed, work.undecided, work.phase);
            let dated_by = generated::turn_since(turn, work.phase);
            work.since = record.and_then(|task| match dated_by {
                Since::Report => task.reports.last().map(|r| r.recorded_at.clone()),
                Since::Sortie => task
                    .sorties
                    .iter()
                    .find(|s| task.current_sortie.as_ref() == Some(&s.id))
                    .map(|s| s.recorded_at.clone()),
                Since::Reopened => {
                    let revised = task.revisions.last().map(|r| r.recorded_at.clone());
                    let rejected = task
                        .assessments
                        .iter()
                        .rfind(|a| a.verdict == Verdict::Reject)
                        .map(|a| a.recorded_at.clone());
                    let at = generated::reopened_at(unix(&revised), unix(&rejected));
                    [revised, rejected]
                        .into_iter()
                        .flatten()
                        .find(|r| unix(&Some(r.clone())) == at)
                }
                Since::None => None,
            });
            let next = generated::turn_next(turn, work.phase);
            work.why = (next == generated::Next::Resume)
                .then(|| record.and_then(|task| task.reports.last()?.resume_when.clone()))
                .flatten();
            if turn == Turn::None {
                continue;
            }
            let who =
                generated::turn_who(turn, &work.judge, &thread.and_then(|t| t.session.clone()));
            turns.push(PulseTurn {
                task: work.task.clone(),
                title: work.title.clone(),
                repository: work.repository.clone(),
                thread: thread.map(|t| t.id.clone()),
                turn,
                main: who.as_ref().is_some_and(|w| live.contains(w)),
                former: who
                    .as_ref()
                    .is_some_and(|w| generated::former_main(held.contains(w), live.contains(w))),
                who,
                next,
                why: work.why.clone(),
                since: work.since.clone(),
                dated_by,
            });
        }
        turns.sort_by(|a, b| {
            let (x, y) = (unix(&a.since), unix(&b.since));
            if generated::pulse_before(x, y) {
                std::cmp::Ordering::Less
            } else if generated::pulse_before(y, x) {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        });
        let shown = usize::try_from(generated::pulse_shown()).unwrap_or(usize::MAX);
        let more = turns.len().saturating_sub(shown) as u64;
        turns.truncate(shown);
        goal.pulse = Pulse {
            met: goal.met,
            total: (goal.work.len() as u64).saturating_sub(goal.dropped),
            latest_known: generated::latest_known(dated, goal.met),
            last,
            turns,
            more,
        };
    }
}
