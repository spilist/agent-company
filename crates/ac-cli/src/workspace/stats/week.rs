//! The last seven days of waiting, so the weekly number on the company index can be
//! traced to each wait and to the record that ends or attributes it.
//!
//! A wait starts at the journal receipt that moves a task into `waiting`, from a waiting or
//! an uncertain report alike, and lasts until a later receipt the Lean `wait_end` calls
//! resumed (`running`, `reported`) or ended (`accepted`, `cancelled`). A stretch made `ready` again stays inside the wait
//! until a worker starts. A wait with no such receipt yet is `open` and counts up to the
//! observation time as a lower bound, never as zero. Only the part inside the window counts.
//!
//! Attribution reads records, never the report's words, through the Lean `wait_holder`: a
//! question about the task (asked on its conversation or naming it in `affects`) that is open
//! names its respondent, the commander first, until a direct answer or the recognition of a
//! comment closes it; after an answer or a receipt making the task
//! ready, the next start belongs to main or automatic resume (`released`); the rest is
//! unattributed.

use crate::journal::generated::Phase;
use crate::journal::types::Journal;
use crate::workspace::board::generated::{WaitEnd, WaitHolder, wait_end, wait_holder};
use crate::workspace::types::{QuestionView, Target, Thread};
use serde::Serialize;

use super::super::task_time::seconds;

const WEEK: i64 = 7 * 86_400;

/// Whom a question waits on: the commander, the session that held the main commission when
/// it was asked, or anyone else, whose time is never attributed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Respondent {
    Commander,
    Main,
    Other,
}

/// A question about a task: whom it waits on, when it was asked, when it stopped being open,
/// and whether an answer (rather than a withdrawal or a successor) closed it.
pub struct Asked {
    pub task: String,
    pub respondent: Respondent,
    pub asked_at: String,
    pub closed_at: Option<String>,
    pub answered: bool,
}

/// Whether `session` held main when the request that asked `question` was recorded, read
/// from the same bind history delivery uses to tell main's own comments.
fn held_main(
    db: &rusqlite::Connection,
    question: &str,
    session: &str,
) -> crate::workspace::Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM main_binds b JOIN workspace_requests r ON r.key=?1
         WHERE b.session=?2 AND b.sequence<r.sequence AND r.sequence<b.until)",
        [question, session],
        |row| row.get(0),
    )?)
}

/// The questions about each task, with the time each one was answered: its recognition, or
/// the answering comment when the respondent answered directly.
pub fn asked(
    db: &rusqlite::Connection,
    threads: &[Thread],
    questions: &[QuestionView],
) -> crate::workspace::Result<Vec<Asked>> {
    use rusqlite::OptionalExtension;
    super::super::delivery::main_history::ensure(db)?;
    let mut found = Vec::new();
    for view in questions {
        let question = &view.question;
        let respondent = if question.respondent == "commander" {
            Respondent::Commander
        } else if held_main(db, &question.id, &question.respondent)? {
            Respondent::Main
        } else {
            Respondent::Other
        };
        let on = threads.iter().find(|t| t.id == question.thread);
        let mut tasks: Vec<&String> = (question.affects.iter())
            .chain(on.map(|t| &t.target))
            .filter_map(|target| match target {
                Target::Task { id } => Some(id),
                _ => None,
            })
            .collect();
        tasks.sort();
        tasks.dedup();
        // A recognized comment answers only from its recognition, which links it; a direct
        // answer from its own comment, as the decision history and the retrospective read it.
        let answer = match (&view.answer, &question.recognition) {
            (Some(_), Some(recognition)) => Some(recognition.recorded_at.clone()),
            (Some(comment), None) => db
                .query_row(
                    "SELECT recorded_at FROM workspace_comments WHERE id=?1",
                    [comment],
                    |row| row.get::<_, String>(0),
                )
                .optional()?,
            (None, _) => None,
        };
        let successor = (view.superseded_by.as_deref())
            .and_then(|id| questions.iter().find(|q| q.question.id == id))
            .map(|q| q.question.recorded_at.clone());
        let closed_at = (answer.clone())
            .or_else(|| question.withdrawal.as_ref().map(|w| w.recorded_at.clone()))
            .or(successor);
        for task in tasks {
            found.push(Asked {
                task: task.clone(),
                respondent,
                asked_at: question.recorded_at.clone(),
                closed_at: closed_at.clone(),
                answered: answer.is_some(),
            });
        }
    }
    Ok(found)
}

#[derive(Serialize, Default)]
pub struct Span {
    pub count: u64,
    pub seconds: u64,
}

#[derive(Serialize, Default)]
pub struct Held {
    pub commander: u64,
    pub main: u64,
    pub released: u64,
    pub unattributed: u64,
}

impl Held {
    fn add(&mut self, holder: WaitHolder, seconds: u64) {
        match holder {
            WaitHolder::Commander => self.commander += seconds,
            WaitHolder::Main => self.main += seconds,
            WaitHolder::Released => self.released += seconds,
            WaitHolder::Unattributed => self.unattributed += seconds,
        }
    }

    fn absorb(&mut self, other: &Held) {
        self.commander += other.commander;
        self.main += other.main;
        self.released += other.released;
        self.unattributed += other.unattributed;
    }
}

#[derive(Serialize)]
pub struct Wait {
    pub task: String,
    /// The key of the receipt that started the wait: the wait report's id.
    pub report: String,
    pub waited_at: String,
    /// The phase that ended the wait (`running`, `reported`, `accepted`, `cancelled`) or `open`.
    pub end: &'static str,
    pub ended_at: Option<String>,
    pub ended_by: Option<String>,
    /// Seconds inside the window.
    pub seconds: u64,
    pub held: Held,
}

#[derive(Serialize)]
pub struct Week {
    pub from: String,
    pub to: String,
    /// Waits that ended with work continuing: a worker started or the same worker reported.
    pub resumed: Span,
    /// Waits that ended with the task accepted or cancelled and no worker after them.
    pub ended: Span,
    pub open: Span,
    pub held: Held,
    pub waits: Vec<Wait>,
}

fn stamp(unix: i64) -> String {
    use time::format_description::well_known::Rfc3339;
    (time::OffsetDateTime::from_unix_timestamp(unix).ok())
        .and_then(|t| t.format(&Rfc3339).ok())
        .unwrap_or_default()
}

fn phase_name(phase: Phase) -> &'static str {
    match phase {
        Phase::Ready => "ready",
        Phase::Running => "running",
        Phase::Waiting => "waiting",
        Phase::Reported => "reported",
        Phase::Accepted => "accepted",
        Phase::Cancelled => "cancelled",
    }
}

/// A question as `(to the commander, asked, closed, answered)` in unix seconds.
type Open = (Respondent, i64, i64, bool);

/// Splits `[lo, hi)` at every recorded instant and adds each piece to its holder.
fn attribute(lo: i64, hi: i64, start: i64, asked: &[Open], ready: &[i64]) -> Held {
    let mut held = Held::default();
    let mut cuts = vec![lo, hi];
    for &(_, a, b, _) in asked {
        cuts.extend([a, b]);
    }
    cuts.extend(ready);
    cuts.retain(|&t| t >= lo && t <= hi);
    cuts.sort();
    cuts.dedup();
    for pair in cuts.windows(2) {
        let t = pair[0];
        let open = |to| {
            asked
                .iter()
                .any(|&(who, a, b, _)| who == to && a <= t && t < b)
        };
        let released = asked
            .iter()
            .any(|&(_, _, b, done)| done && b > start && b <= t)
            || ready.iter().any(|&r| r <= t);
        let holder = wait_holder(
            open(Respondent::Commander),
            open(Respondent::Main),
            released,
        );
        held.add(holder, (pair[1] - t) as u64);
    }
    held
}

pub(crate) struct Event {
    pub(crate) sequence: i64,
    pub(crate) key: String,
    pub(crate) object: String,
    pub(crate) actor: String,
    pub(crate) recorded_at: String,
    pub(crate) phase: Option<Phase>,
}

pub(super) fn events(journal: &Journal) -> Vec<Event> {
    journal
        .entries
        .iter()
        .map(|entry| Event {
            sequence: entry.sequence,
            key: entry.receipt.key.clone(),
            object: entry.receipt.object.clone(),
            actor: entry.request.actor.clone(),
            recorded_at: entry.receipt.recorded_at.clone(),
            phase: entry.receipt.state.map(|state| state.phase),
        })
        .collect()
}

#[cfg(test)]
pub(super) fn project(journal: &Journal, asked: &[Asked]) -> Option<Week> {
    project_events(journal, asked, &events(journal))
}

pub(crate) fn project_events(journal: &Journal, asked: &[Asked], events: &[Event]) -> Option<Week> {
    let to = seconds(&journal.observed_at)?;
    let from = to - WEEK;
    let mut week = Week {
        from: stamp(from),
        to: journal.observed_at.clone(),
        resumed: Span::default(),
        ended: Span::default(),
        open: Span::default(),
        held: Held::default(),
        waits: Vec::new(),
    };
    for task in &journal.tasks {
        let mut entries: Vec<_> = events
            .iter()
            .filter(|e| e.object == task.id)
            .filter_map(|e| Some((e, e.phase?, seconds(&e.recorded_at)?)))
            .collect();
        entries.sort_by_key(|&(e, _, at)| (at, e.sequence));
        let questions: Vec<Open> = (asked.iter().filter(|q| q.task == task.id))
            .filter_map(|q| {
                let closed = q.closed_at.as_deref().and_then(seconds);
                Some((
                    q.respondent,
                    seconds(&q.asked_at)?,
                    closed.unwrap_or(i64::MAX),
                    q.answered,
                ))
            })
            .collect();
        let mut i = 0;
        while i < entries.len() {
            let (begin, phase, start) = entries[i];
            let entered = phase == Phase::Waiting && (i == 0 || entries[i - 1].1 != Phase::Waiting);
            i += 1;
            if !entered {
                continue;
            }
            let mut ready = Vec::new();
            let mut stop = None;
            while let Some(&(e, phase, at)) = entries.get(i) {
                match wait_end(phase) {
                    WaitEnd::Waiting => {}
                    WaitEnd::Released => ready.push(at),
                    WaitEnd::Resumed | WaitEnd::Ended => {
                        stop = Some((e, phase, at));
                        break;
                    }
                }
                i += 1;
            }
            let end = stop.map_or(to, |(_, _, at)| at);
            let (lo, hi) = (start.max(from), end.min(to));
            if hi < lo {
                continue;
            }
            let held = attribute(lo, hi, start, &questions, &ready);
            let span = match stop.map(|(_, phase, _)| wait_end(phase)) {
                None => &mut week.open,
                Some(WaitEnd::Ended) => &mut week.ended,
                Some(_) => &mut week.resumed,
            };
            span.count += 1;
            span.seconds += (hi - lo) as u64;
            week.held.absorb(&held);
            week.waits.push(Wait {
                task: task.id.clone(),
                report: begin.key.clone(),
                waited_at: begin.recorded_at.clone(),
                end: stop.map_or("open", |(_, phase, _)| phase_name(phase)),
                ended_at: stop.map(|(e, _, _)| e.recorded_at.clone()),
                ended_by: stop.map(|(e, _, _)| e.actor.clone()),
                seconds: (hi - lo) as u64,
                held,
            });
        }
    }
    week.waits.sort_by(|a, b| {
        (b.seconds.cmp(&a.seconds))
            .then(a.task.cmp(&b.task))
            .then(a.waited_at.cmp(&b.waited_at))
    });
    Some(week)
}

#[cfg(test)]
mod tests;
