use super::{
    Acceptance, Decision, Goal, Holder, Pulse, PulseResult, PulseTurn, ThreadView, generated,
    generated::{Since, Turn, WaitRole, wait_role},
};
use crate::board::{
    task_time::timestamp,
    types::{Target, Thread},
};
use crate::journal::{
    Journal,
    generated::Phase,
    prerequisites::{self, By},
    types::{Task, Verdict},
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
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        queued: bool,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        held: bool,
        /// When the current turn began (Lean `turnSince`); none when no record dates it.
        since: Option<String>,
        /// The resume condition a waiting task's latest report names.
        why: Option<String>,
    },
}

pub(super) fn own_threads<C>(threads: &[Thread<C>]) -> HashMap<&str, &Thread<C>> {
    let own = |thread| Some((crate::board::threads::own_task(thread)?, thread));
    threads.iter().filter_map(own).collect()
}

fn live_question<C>(threads: &[Thread<C>], questions: &[super::QuestionView], task: &str) -> bool {
    let object = |target: &Target| match target {
        Target::Task { id } | Target::Mission { id } => Some(id.clone()),
        _ => None,
    };
    questions.iter().any(|q| {
        let target = threads
            .iter()
            .find(|t| t.id == q.question.thread)
            .and_then(|t| object(&t.target));
        let affects: Vec<String> = q.question.affects.iter().filter_map(object).collect();
        matches!(
            q.state,
            crate::board::threads::generated::Asking::Waiting
                | crate::board::threads::generated::Asking::Yours
        ) && crate::board::threads::generated::undecided(task, &target, &affects, q.state)
    })
}

pub fn waiting(
    goals: &[Goal],
    every: &[Thread],
    threads: &[ThreadView],
    decisions: &[Decision],
    viewer: Option<&str>,
    inbox: bool,
    reviewers: &HashMap<String, String>,
) -> Vec<Wait> {
    let mut covered: HashSet<_> = decisions.iter().map(|d| d.thread.as_str()).collect();
    let by_task = own_threads(every);
    let mut work = Vec::new();
    for goal in goals {
        for task in &goal.work {
            let thread = by_task.get(task.task.as_str());
            if inbox && thread.is_none() {
                continue;
            }
            let session = match wait_role(goal.closed, task.undecided, task.phase) {
                WaitRole::Judge => reviewers.get(&task.task).cloned(),
                WaitRole::Session => task
                    .resumer
                    .clone()
                    .unwrap_or_else(|| thread.and_then(|t| t.session.clone())),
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
                queued: task.queued,
                held: task.held,
                since: task.since.clone(),
                why: task.why.clone(),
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

impl super::GoalWork {
    pub(crate) fn with_wait_step<C>(
        mut self,
        task: &Task,
        journal: &Journal,
        threads: &[Thread<C>],
        questions: &[super::QuestionView],
    ) -> Self {
        let live = live_question(threads, questions, &task.id);
        if let Some(step) =
            prerequisites::next_step(task, prerequisites::among(&journal.tasks)).filter(|_| !live)
        {
            if step.by == By::Member && super::threads::task_held(threads, &task.id) {
                self.apply_hold(true);
            } else {
                self.standing = step.text;
                self.resumes_by = Some(step.by);
            }
        }
        self
    }

    pub(crate) fn apply_hold(&mut self, paused: bool) {
        if !self.undecided && paused {
            self.held = true;
            self.standing = crate::board::schedule::generated::follow_up(true, false, false, "");
        }
    }

    /// Holds a decided report on its recorded wait, as the pulse and the installed-report notice read it.
    pub fn hold_report(
        &mut self,
        db: &rusqlite::Connection,
        asked: &[super::QuestionView],
        report: &str,
        wait: super::ReportWait,
    ) -> super::Result<()> {
        if self.phase == Phase::Reported && !self.undecided {
            self.apply_hold(wait(db, asked, &self.task, report)?.is_some());
        }
        Ok(())
    }

    /// Whether `viewer` owes the report's assessment now (Lean `assessing`).
    pub fn assessing(&self, viewer: Option<&str>) -> bool {
        let mine = viewer == Some(self.judge.as_str());
        generated::assessing(mine, self.undecided, self.held, self.queued, self.phase)
    }

    /// A recorded hold on ready work comes before an earlier start, as the pool lists it.
    pub fn step(&self) -> Option<&str> {
        let released = self.resumes_by == Some(By::Member);
        let offered = self.resumes_by.is_some() && !(released && self.start.is_some());
        if (self.held && matches!(self.phase, Phase::Ready | Phase::Waiting)) || offered {
            return Some(&self.standing);
        }
        if !self.undecided
            && let Some(start) = &self.start
        {
            return Some(&start.next);
        }
        (self.held || self.queued).then_some(self.standing.as_str())
    }
}

/// Fills each goal's pulse, and each task's `since` and `why`, for every viewer alike: whose turn
/// each task is (Lean `pulseTurn`, who by `turnWho`), what comes next (`turnNext`), the record that
/// dates the turn (`turnSince`, `reopenedAt`), oldest first (`pulseBefore`) up to `pulseShown`,
/// and the goal’s first acceptance. Only an actual binding establishes a main tenure. A report's
/// hold reads every question (`asked`); only the pending answers keep to the reader's `questions`.
pub fn pulse<C>(
    (landing, installed): (&super::Landing, Option<&str>),
    (questions, asked): (&[super::QuestionView], &[super::QuestionView]),
    goals: &mut [Goal],
    threads: &[Thread<C>],
    journal: &Journal,
    db: &rusqlite::Connection,
    reviewers: &HashMap<String, String>,
) -> crate::board::Result<()> {
    let mains = crate::board::lifecycle::Mains::read(db)?;
    let live = &mains.live;
    let by_task = own_threads(threads);
    let records: HashMap<_, _> = journal.tasks.iter().map(|t| (t.id.as_str(), t)).collect();
    super::queue_steps(landing, installed, &records, goals, None);
    // Milliseconds since the epoch, as the Lean rules compare them; an unreadable time is undated.
    let unix = |at: &Option<String>| {
        at.as_deref()
            .and_then(timestamp)
            .and_then(|t| u64::try_from(t.unix_timestamp_nanos() / 1_000_000).ok())
    };
    let deciders = super::resumer::resolve(goals, (asked, threads), reviewers, live);
    for goal in goals {
        let mut turns: Vec<PulseTurn> = Vec::new();
        let mut last: Option<PulseResult> = None;
        let mut dated = 0;
        let mut latest_time = None;
        for work in &mut goal.work {
            let thread = by_task.get(work.task.as_str());
            let record = records.get(work.task.as_str());
            if let Some(report) = record.and_then(|t| t.latest_report.as_deref()) {
                work.hold_report(db, asked, report, landing.wait)?;
            }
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
            work.dated_by = Some(dated_by);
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
            let unavailable = turn == Turn::Judge
                && !work.queued
                && !work.held
                && !reviewers.contains_key(&work.task);
            let next = generated::turn_next(
                unavailable || work.held || work.start.is_some(),
                work.queued,
                turn,
                work.phase,
            );
            let prose = work.explain_wait(next, record.copied(), &records);
            let who =
                generated::turn_who(turn, &work.judge, &thread.and_then(|t| t.session.clone()))
                    .filter(|w| {
                        !unavailable
                            || generated::former_main(mains.held(w), live.as_ref() == Some(w))
                    });
            let who = work.resumer_or(who);
            let who = deciders.get(&work.task).cloned().or(who);
            let is_live = who.is_some() && live == &who;
            let was_main = who.as_ref().is_some_and(|w| mains.held(w));
            let holder = Holder {
                main: is_live,
                former: generated::former_main(was_main, is_live),
                who,
            };
            work.holder = holder.who.is_some().then(|| holder.clone());
            if turn == Turn::None {
                continue;
            }
            turns.push(PulseTurn {
                task: work.task.clone(),
                title: work.title.clone(),
                repository: work.repository.clone(),
                thread: thread.map(|t| t.id.clone()),
                turn,
                holder,
                next,
                step: if unavailable {
                    Some(super::stops::NO_REVIEWER.into())
                } else {
                    let awaits = (next == generated::Next::Assess).then_some(&*work.standing);
                    work.step().filter(|_| !prose).or(awaits).map(str::to_owned)
                },
                pickup: work.resumes_by == Some(By::Member),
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
        // Only questions visible to this reader. Their own questions already have decision cards.
        let pending_answers = questions
            .iter()
            .filter(|q| q.state == crate::board::threads::generated::Asking::Waiting)
            .filter(|q| {
                let held =
                    |w: &super::GoalWork| w.undecided && super::resumer::holds(q, &w.task, threads);
                goal.work.iter().any(held)
            })
            .map(|q| super::PendingAnswer::of(&q.question))
            .collect();
        goal.pulse = Pulse {
            pending_answers,
            met: goal.met,
            total: (goal.work.len() as u64).saturating_sub(goal.dropped),
            latest_known: generated::latest_known(dated, goal.met),
            last,
            turns,
            more,
        };
    }
    Ok(())
}

/// One report's turn after the queue: the queue held it (Board `queueStep`) and has installed it,
/// so its next action changed to its judge's assessment (Board `assessing`).
pub fn assess_key(task: &str, report: &str) -> String {
    let identity = serde_json::json!([task, report]);
    format!(
        "assess-due-{}",
        crate::storage::digest(identity.to_string().as_bytes())
    )
}

#[test]
fn each_report_of_a_task_has_its_own_assessment_notice() {
    assert_ne!(assess_key("work", "first"), assess_key("work", "second"));
}

#[test]
fn another_conversation_about_a_task_does_not_own_its_routing() {
    let about = |id: &str| Thread {
        id: id.into(),
        target: Target::Task { id: "work".into() },
        revision: 1,
        generation: 1,
        session: None,
        route_role: None,
        hold_seconds: 0,
        context: (),
    };
    assert!(own_threads(&[about("aside")]).is_empty());
    assert!(own_threads(&[about("work")]).contains_key("work"));
}
