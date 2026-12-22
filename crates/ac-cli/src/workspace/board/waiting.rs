use super::{
    Acceptance, Decision, Goal, Pulse, PulseResult, PulseTurn, ThreadView, generated,
    generated::{Since, Turn, WaitRole, wait_role},
};
use crate::journal::{Journal, generated::Phase, types::Verdict};
use crate::workspace::{
    task_time::timestamp,
    types::{Target, Thread},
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
        /// Whether its goal's pulse draws this task, so a screen that draws that goal need not.
        pulsed: bool,
    },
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
    let by_task: HashMap<_, _> = every
        .iter()
        .filter_map(|t| match &t.target {
            // Only the original task conversation owns routing.
            Target::Task { id } if *id == t.id => Some((id, t)),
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
                WaitRole::Judge => reviewers.get(&task.task).cloned(),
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
                queued: task.queued,
                held: task.held,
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

impl super::GoalWork {
    /// A recorded wait on a report, or a thread hold on ready work as the pool reads it.
    pub(in crate::workspace) fn apply_hold(&mut self, paused: bool) {
        if matches!(self.phase, Phase::Reported | Phase::Ready) && !self.undecided && paused {
            self.held = true;
            self.standing =
                crate::workspace::schedule::generated::follow_up(true, false, false, "");
        }
    }

    /// Holds a decided report on its recorded wait, as the pulse and the installed-report notice read it.
    pub(in crate::workspace) fn hold_report(
        &mut self,
        db: &rusqlite::Connection,
        asked: &[super::QuestionView],
        report: &str,
    ) -> super::Result<()> {
        if self.phase == Phase::Reported && !self.undecided {
            self.apply_hold(recorded_wait(db, asked, &self.task, report)?.is_some());
        }
        Ok(())
    }

    /// Whether `viewer` owes the report's assessment now (Lean `assessing`).
    pub(in crate::workspace) fn assessing(&self, viewer: Option<&str>) -> bool {
        let mine = viewer == Some(self.judge.as_str());
        generated::assessing(mine, self.undecided, self.held, self.queued, self.phase)
    }

    /// A recorded hold on ready work comes before an earlier start, as the pool lists it.
    pub(in crate::workspace) fn step(&self) -> Option<&str> {
        if self.held && self.phase == Phase::Ready {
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

/// The recorded wait on a task's latest report (Lean `assessing`'s `held`): an unsettled question
/// about it or a held installation choice. Every reader, the Board pulse, the premortem and the
/// installed-report notice, reads it here from every question (`asked`, never one session's) and
/// the stored comments that decide it.
pub(in crate::workspace) fn recorded_wait(
    db: &rusqlite::Connection,
    asked: &[super::QuestionView],
    task: &str,
    report: &str,
) -> super::Result<Option<serde_json::Value>> {
    crate::workspace::landing::manual::report_wait(asked, task, report, || {
        // The rule reads what the commander said here and each question with its answer.
        let mut ids: Vec<String> = db
            .prepare_cached(
                "SELECT id FROM workspace_comments WHERE thread=?1 AND actor='commander'",
            )?
            .query_map([task], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        for asked in asked.iter().filter(|q| q.question.thread == task) {
            ids.push(asked.question.id.clone());
            ids.extend(asked.answer.clone());
        }
        ids.sort();
        ids.dedup();
        Ok(serde_json::json!(crate::workspace::store::comments_by_id(
            db, &ids
        )?))
    })
}

fn screen_unavailable(check: &serde_json::Value) -> Option<String> {
    (check["screens"]["outcome"] == "capture unavailable")
        .then(|| check["screens"]["reason"].as_str())
        .flatten()
        .filter(|reason| !reason.trim().is_empty())
        .map(|reason| reason.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// The same read transaction supplies the task, gate and publication record.
/// Compare only with the installed build. A board read never fetches Git or authorizes an action.
pub(in crate::workspace) fn queue_steps(
    db: &rusqlite::Connection,
    installed: Option<&str>,
    records: &HashMap<&str, &crate::journal::types::Task>,
    goals: &mut [Goal],
    mut evidence: Option<&mut serde_json::Value>,
) -> super::Result<()> {
    use crate::workspace::landing;
    use rusqlite::OptionalExtension;
    use serde_json::Value;

    let enabled = landing::serial::enabled();
    if (!enabled && evidence.is_none()) || !db.table_exists(None, "landing_progress")? {
        return Ok(());
    }
    let installed = installed.filter(|s| landing::oid(s));
    let checks = db.table_exists(None, "landing_checks")?;
    let mut query = db.prepare(if checks {
        "SELECT p.status, c.snapshot FROM landing_progress p
         LEFT JOIN landing_checks c ON c.report=p.report WHERE p.task=?1 AND p.report=?2"
    } else {
        "SELECT status, NULL FROM landing_progress WHERE task=?1 AND report=?2"
    })?;
    for row in goals
        .iter_mut()
        .flat_map(|g| &mut g.work)
        .filter(|w| w.phase == Phase::Reported && w.repository == "ac")
    {
        let Some(report) = records.get(row.task.as_str()).and_then(|t| {
            t.reports
                .iter()
                .find(|r| Some(&r.id) == t.latest_report.as_ref())
        }) else {
            continue;
        };
        if report.commit.is_none() || report.outcome != crate::journal::types::Outcome::Delivered {
            continue;
        }
        let mode = landing::serial::queue_mode(
            report
                .evidence
                .iter()
                .map(|e| (Some(e.reference.as_str()), Some(e.observation.as_str()))),
        );
        let pass = report
            .gate
            .as_ref()
            .is_some_and(|g| g.status == crate::journal::GateStatus::Pass);
        let eligible = landing::generated::serial_entry(pass, mode.is_some(), &mode);
        let (status, snapshot) = query
            .query_row([&row.task, &report.id], |r| {
                Ok((
                    r.get::<_, Option<String>>(0)?,
                    r.get::<_, Option<String>>(1)?,
                ))
            })
            .optional()?
            .unwrap_or_default();
        let check: Value = snapshot
            .as_deref()
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or_default();
        if let Some(reason) = check["blocked"].as_str().filter(|s| !s.is_empty())
            && crate::workspace::landing::queue_blocked(&check)
        {
            row.standing = format!("Queue blocked · {reason}");
            continue;
        }
        if enabled && !eligible && !row.undecided && (pass || report.gate.is_none()) {
            let missing = if pass {
                "valid queue request"
            } else {
                "passing check"
            };
            row.standing = format!("Not in the landing queue · the report has no {missing}");
        }
        let base = check["base"].as_str().filter(|s| landing::oid(s));
        if let (Some(hints), Some(status)) = (evidence.as_deref_mut(), status.as_deref()) {
            let mut hint = serde_json::json!({"status":status});
            if status == "active" && check.is_object() {
                hint["publishing"] = (check["publishing"] == true).into();
                if screen_unavailable(&check).is_some() {
                    hint["screen"] = check["screens"].clone();
                }
                if let (Some(base), Some(head)) =
                    (base, check["head"].as_str().filter(|s| landing::oid(s)))
                {
                    hint["base"] = base.into();
                    hint["head"] = head.into();
                }
            }
            hints[&report.id] = hint;
        }
        if let Some(step) = super::generated::queue_step(
            row.undecided,
            enabled && checks && eligible,
            !landing::supervisor::pending(status.as_deref()),
            check["publishing"] == true,
            check["ready"] == true,
            base.is_some() && installed.is_some(),
            base != installed,
        ) {
            row.queued = true;
            row.standing = step;
        }
        if let Some(reason) = screen_unavailable(&check) {
            row.standing = format!("{} · screen unavailable: {reason}", row.standing);
        }
    }
    Ok(())
}

/// Fills each goal's pulse, and each task's `since` and `why`, for every viewer alike: whose turn
/// each task is (Lean `pulseTurn`, who by `turnWho`), what comes next (`turnNext`), the record that
/// dates the turn (`turnSince`, `reopenedAt`), oldest first (`pulseBefore`) up to `pulseShown`,
/// and the goal’s first acceptance. Only an actual binding establishes a main tenure. A report's
/// hold reads every question (`asked`); only the pending answers keep to the reader's `questions`.
pub fn pulse<C>(
    installed: Option<&str>,
    (questions, asked): (&[super::QuestionView], &[super::QuestionView]),
    goals: &mut [Goal],
    threads: &[Thread<C>],
    journal: &Journal,
    db: &rusqlite::Connection,
    reviewers: &HashMap<String, String>,
) -> crate::workspace::Result<()> {
    let mains = crate::workspace::lifecycle::Mains::read(db)?;
    let live = &mains.live;
    let by_task: HashMap<_, _> = threads
        .iter()
        .filter_map(|t| match &t.target {
            Target::Task { id } if *id == t.id => Some((id.as_str(), t)),
            _ => None,
        })
        .collect();
    let records: HashMap<_, _> = journal.tasks.iter().map(|t| (t.id.as_str(), t)).collect();
    queue_steps(db, installed, &records, goals, None)?;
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
            if let Some(report) = record.and_then(|t| t.latest_report.as_deref()) {
                work.hold_report(db, asked, report)?;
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
            work.why = (next == generated::Next::Resume)
                .then(|| record.and_then(|task| task.reports.last()?.resume_when.clone()))
                .flatten();
            if turn == Turn::None {
                continue;
            }
            let who = generated::turn_who(
                crate::workspace::perf::automatic(&work.task),
                turn,
                &work.judge,
                &thread.and_then(|t| t.session.clone()),
            )
            .filter(|w| {
                !unavailable || generated::former_main(mains.held(w), live.as_ref() == Some(w))
            });
            turns.push(PulseTurn {
                task: work.task.clone(),
                title: work.title.clone(),
                repository: work.repository.clone(),
                thread: thread.map(|t| t.id.clone()),
                turn,
                main: who.as_ref().is_some_and(|w| live.as_ref() == Some(w)),
                former: who.as_ref().is_some_and(|w| {
                    generated::former_main(mains.held(w), live.as_ref() == Some(w))
                }),
                who,
                next,
                step: if unavailable {
                    Some(super::stops::NO_REVIEWER.into())
                } else {
                    work.step().map(str::to_owned)
                },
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
            .filter(|q| q.state == generated::Asking::Waiting)
            .filter_map(|q| {
                let question = &q.question;
                let thread = threads.iter().find(|t| t.id == question.thread)?;
                let target = super::object(&thread.target);
                let affects: Vec<_> = question.affects.iter().filter_map(super::object).collect();
                goal.work
                    .iter()
                    .any(|w| {
                        w.undecided && generated::undecided(&w.task, &target, &affects, q.state)
                    })
                    .then(|| super::PendingAnswer {
                        who: question.respondent.clone(),
                        thread: thread.id.clone(),
                        question: question.id.clone(),
                    })
            })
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

#[cfg(test)]
mod tests {
    use super::screen_unavailable;
    use serde_json::json;

    #[test]
    fn unavailable_screen_reason_is_board_text() {
        let check = json!({"screens":{"outcome":"capture unavailable","reason":"Screen browser failed.\nMissing dependency"}});
        assert_eq!(
            screen_unavailable(&check).as_deref(),
            Some("Screen browser failed. Missing dependency")
        );
        assert_eq!(
            screen_unavailable(&json!({"screens":{"outcome":"no visible change"}})),
            None
        );
    }
}
