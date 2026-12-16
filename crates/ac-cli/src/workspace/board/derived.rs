//! The work made from a conversation, as the conversation's own readers see it: what each task
//! covers, who took it last and what came back last, without reading any message text.
use super::{GoalWork, generated};
use crate::journal::types::{Assessment, Journal, Outcome, Report, Sortie, Task, Verdict};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;

/// One task a `work` interpretation made from this conversation.
#[derive(Debug, Serialize)]
pub struct Derived {
    pub task: String,
    pub title: String,
    /// The task's current revision: requirements may have changed since the work was made.
    pub revision: u64,
    pub interpretation: Made,
    /// The task's standing as its goal shows it in the same snapshot.
    pub phase: crate::journal::generated::Phase,
    pub label: String,
    pub standing: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accepted: Option<super::Acceptance>,
    /// The last take; none when nobody ever took the task.
    pub take: Option<Take>,
    /// The last report or wait; none when nothing came back.
    pub result: Option<Returned>,
}

/// The `work` interpretation: who made the task and how much of the conversation it had read.
/// `read_up_to` is the conversation's extent then, not the message the work came from.
#[derive(Debug, Serialize)]
pub struct Made {
    pub id: String,
    pub by: Option<String>,
    pub at: Option<String>,
    pub read_up_to: Value,
}

#[derive(Debug, Serialize)]
pub struct Take {
    pub sortie: String,
    /// The session that took it, as the journal records the take.
    pub by: String,
    pub at: String,
    /// The task revision it was taken against.
    pub revision: u64,
    /// Still the task's current sortie; rework, revision or cancellation ends it.
    pub current: bool,
}

#[derive(Debug, Serialize)]
pub struct Returned {
    pub report: String,
    /// The take this report or wait came from, which a later take does not replace.
    pub sortie: String,
    pub by: String,
    pub at: String,
    pub outcome: Outcome,
    pub commit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gate: Option<crate::journal::types::GateStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resume_when: Option<String>,
    /// Still the report the task stands on.
    pub current: bool,
    /// The consumer's last verdict on this report.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verdict: Option<Judged>,
}

#[derive(Debug, Serialize)]
pub struct Judged {
    pub verdict: Verdict,
    pub by: String,
    pub at: String,
}

/// The `work` interpretations and the journal's tasks, read once per snapshot.
pub struct Index<'a> {
    pairs: Vec<(String, String)>,
    records: HashMap<(&'a str, &'a str), &'a Value>,
    tasks: HashMap<&'a str, &'a Task>,
}

impl<'a> Index<'a> {
    pub fn new(interpretations: &'a [Value], journal: &'a Journal) -> Self {
        let mut pairs = vec![];
        let mut records = HashMap::new();
        for record in interpretations.iter().filter(|i| i["kind"] == "work") {
            if let (Some(thread), Some(task)) =
                (record["thread"].as_str(), record["object"].as_str())
            {
                pairs.push((thread.to_owned(), task.to_owned()));
                records.insert((thread, task), record);
            }
        }
        let tasks = journal.tasks.iter().map(|t| (t.id.as_str(), t)).collect();
        Self {
            pairs,
            records,
            tasks,
        }
    }

    /// The tasks `work` made from `thread`, by Lean `named` over the `work` pairs alone. Lean
    /// `concerned` is not used: it widens to every task of a named mission, which would show a
    /// sibling task of the same goal that this conversation never produced.
    pub fn of(&self, thread: &str, goals: &HashMap<&String, &GoalWork>) -> Vec<Derived> {
        generated::named(thread, &None, &[], &self.pairs)
            .iter()
            .filter_map(|id| {
                let record = self.records.get(&(thread, id.as_str()))?;
                let task = self.tasks.get(id.as_str())?;
                // Every task has a row under its goal: goals are built from every mission's tasks
                // before any narrowing, so this drops nothing a reader could otherwise see.
                Some(entry(task, goals.get(&task.id)?, record))
            })
            .collect()
    }
}

fn entry(task: &Task, row: &GoalWork, record: &Value) -> Derived {
    let text = |key: &str| record[key].as_str().map(str::to_owned);
    Derived {
        task: task.id.clone(),
        title: row.title.clone(),
        revision: task.state.revision,
        interpretation: Made {
            id: text("id").unwrap_or_default(),
            by: text("actor"),
            at: text("recorded_at"),
            read_up_to: record["basis"]["coverage"].clone(),
        },
        phase: row.phase,
        label: row.label.clone(),
        standing: row.standing.clone(),
        since: row.since.clone(),
        why: row.why.clone(),
        accepted: row.accepted.clone(),
        take: task.sorties.last().map(|s| take(task, s)),
        result: task.reports.last().map(|r| returned(task, r)),
    }
}

fn take(task: &Task, sortie: &Sortie) -> Take {
    Take {
        sortie: sortie.id.clone(),
        by: sortie.owner.clone(),
        at: sortie.recorded_at.clone(),
        revision: sortie.basis.revision,
        current: task.current_sortie.as_ref() == Some(&sortie.id),
    }
}

fn returned(task: &Task, report: &Report) -> Returned {
    let judged = |a: &Assessment| Judged {
        verdict: a.verdict,
        by: a.consumer.clone(),
        at: a.recorded_at.clone(),
    };
    Returned {
        report: report.id.clone(),
        sortie: report.sortie.clone(),
        by: report.actor.clone(),
        at: report.recorded_at.clone(),
        outcome: report.outcome,
        commit: report.commit.clone(),
        gate: report.gate.as_ref().map(|g| g.status),
        resume_when: report.resume_when.clone(),
        current: task.latest_report.as_ref() == Some(&report.id),
        verdict: task
            .assessments
            .iter()
            .rfind(|a| a.report == report.id)
            .map(judged),
    }
}
