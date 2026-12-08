pub(super) mod generated;
#[cfg(test)]
mod model_tests;

use super::{Result, delivery, types::*, wiki::Wiki};
use crate::journal::Journal;
use generated::Asking;
use rusqlite::Connection;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashSet;

/// A conversation's standing for the one looking at it.
#[derive(Debug, Serialize)]
pub struct Status {
    pub state: &'static str,
    pub label: &'static str,
    pub needs_me: bool,
}

/// The interpretation a conversation is read by, and whether it still stands.
#[derive(Debug, Serialize)]
pub struct Interpretation {
    pub frame: String,
    pub current: bool,
}

#[derive(Debug, Serialize)]
pub struct ThreadView {
    #[serde(flatten)]
    pub thread: Thread,
    pub status: Status,
    pub interpretation: Option<Interpretation>,
}

#[derive(Debug, Serialize)]
pub struct Goal {
    pub mission: String,
    pub title: String,
    pub closed: bool,
}

fn millis(db: &Connection, time: &str) -> Result<Option<u64>> {
    let value: Option<i64> = db.query_row(
        "SELECT CAST(ROUND((julianday(?1)-2440587.5)*86400000.0) AS INTEGER)",
        [time],
        |row| row.get(0),
    )?;
    Ok(value.and_then(|value| u64::try_from(value).ok()))
}

/// The missions and tasks an interpretation concerns: its conversation's target, its links, what
/// the conversation was interpreted into, and each such task's mission and mission's tasks.
fn concerned<'a>(
    thread: &'a Thread,
    frame: &'a Frame,
    interpretations: &'a [Value],
    journal: &'a Journal,
) -> HashSet<&'a str> {
    let mut tasks = HashSet::new();
    let mut missions = HashSet::new();
    for target in std::iter::once(&thread.target).chain(&frame.links) {
        match target {
            Target::Task { id } => tasks.insert(id.as_str()),
            Target::Mission { id } => missions.insert(id.as_str()),
            _ => false,
        };
    }
    for interpretation in interpretations.iter().filter(|i| i["thread"] == thread.id) {
        if let Some(object) = interpretation["object"].as_str() {
            if interpretation["kind"] == "work" {
                tasks.insert(object);
            } else {
                missions.insert(object);
            }
        }
    }
    let mut objects: HashSet<&str> = tasks.union(&missions).copied().collect();
    for task in &journal.tasks {
        if tasks.contains(task.id.as_str()) || missions.contains(task.mission.as_str()) {
            objects.extend([task.id.as_str(), task.mission.as_str()]);
        }
    }
    objects
}

fn interpretation(
    db: &Connection,
    thread: &Thread,
    frames: &[Frame],
    interpretations: &[Value],
    journal: &Journal,
) -> Result<Option<Interpretation>> {
    let Some(frame) = frames.iter().rev().find(|f| f.thread == thread.id) else {
        return Ok(None);
    };
    let objects = concerned(thread, frame, interpretations, journal);
    let entries = journal
        .entries
        .iter()
        .filter(|entry| objects.contains(entry.receipt.object.as_str()))
        .map(|entry| millis(db, &entry.receipt.recorded_at))
        .collect::<Result<Vec<_>>>()?;
    Ok(Some(Interpretation {
        frame: frame.id.clone(),
        current: generated::frame_current(
            frame.basis == thread.basis,
            millis(db, &frame.recorded_at)?,
            &entries,
        ),
    }))
}

pub struct Sources<'a> {
    pub actor: Option<&'a str>,
    pub journal: &'a Journal,
    pub frames: &'a [Frame],
    pub interpretations: &'a [Value],
    pub questions: &'a [QuestionView],
    pub comments: &'a [Comment],
    pub wiki: &'a Wiki,
    pub delivery: &'a delivery::Projection,
}

pub fn threads(
    db: &Connection,
    threads: Vec<Thread>,
    sources: &Sources,
) -> Result<Vec<ThreadView>> {
    threads
        .into_iter()
        .map(|thread| {
            let interpretation = interpretation(
                db,
                &thread,
                sources.frames,
                sources.interpretations,
                sources.journal,
            )?;
            let frame = interpretation
                .as_ref()
                .and_then(|i| sources.frames.iter().find(|f| f.id == i.frame));
            let task = match &thread.target {
                Target::Task { id } => sources.journal.tasks.iter().find(|t| t.id == *id),
                _ => None,
            };
            let asks = |state| {
                sources
                    .questions
                    .iter()
                    .any(|q| q.question.thread == thread.id && q.state == state)
            };
            let adopted = sources
                .wiki
                .publications
                .iter()
                .find(|p| p.publication.thread == thread.id && p.head);
            let facts = generated::Thread {
                asked: asks(Asking::Yours),
                consumer: task
                    .is_some_and(|t| sources.actor == Some(t.requirements().consumer.as_str())),
                outdated: asks(Asking::Stale),
                framed: frame.is_some(),
                current: interpretation.as_ref().is_some_and(|i| i.current),
                raised: frame.map_or(Attention::None, |f| f.attention.clone()),
                published: adopted.is_some(),
                verified: adopted.is_some_and(|p| p.current),
                phase: task.map(|t| t.state.phase),
                owned: thread.session.is_some(),
                commander: sources.actor == Some("commander"),
                pending: sources
                    .delivery
                    .pending
                    .iter()
                    .any(|p| p.thread == thread.id),
            };
            let status = generated::status(&facts);
            let spoken = sources
                .comments
                .iter()
                .any(|c| c.thread == thread.id && c.actor == "commander");
            Ok(ThreadView {
                status: Status {
                    state: status.name(),
                    label: status.label(spoken),
                    needs_me: generated::needs_me(&facts),
                },
                interpretation,
                thread,
            })
        })
        .collect()
}

pub fn goals(journal: &Journal) -> Vec<Goal> {
    journal
        .missions
        .iter()
        .map(|mission| {
            let work: Vec<_> = journal
                .tasks
                .iter()
                .filter(|task| task.mission == mission.id)
                .map(|task| task.state.phase)
                .collect();
            Goal {
                mission: mission.id.clone(),
                title: mission.current().title.clone(),
                closed: generated::goal_closed(&work),
            }
        })
        .collect()
}

/// Marks each message against what its conversation's adopted knowledge and latest interpretation read.
pub fn mark(comments: &mut [Comment], frames: &[Frame], wiki: &Wiki) {
    let mut places = std::collections::HashMap::<String, u64>::new();
    for comment in comments {
        let adopted = wiki
            .publications
            .iter()
            .find(|p| p.publication.thread == comment.thread && p.head)
            .map(|p| p.publication.basis.as_ref().map_or(0, |b| b.coverage.count));
        let interpreted = frames
            .iter()
            .rev()
            .find(|f| f.thread == comment.thread)
            .map(|f| f.basis.coverage.count);
        let place = places.entry(comment.thread.clone()).or_insert(0);
        comment.mark = generated::mark(adopted, interpreted, *place);
        *place += 1;
    }
}

pub fn order(conditions: &mut [Condition]) {
    conditions.sort_by(|a, b| {
        generated::urgency(a.level)
            .cmp(&generated::urgency(b.level))
            .then_with(|| a.subject.cmp(&b.subject))
    });
}
