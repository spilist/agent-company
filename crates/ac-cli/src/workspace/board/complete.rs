use super::*;
use crate::journal::generated::Phase;
use crate::journal::types::Task;
use crate::workspace::{conversation, types::Thread};
use rusqlite::Connection;
use std::collections::{HashMap, HashSet};

struct Stored {
    id: String,
    actor: String,
    sequence: i64,
    request_sequence: i64,
    version: i64,
    kind: String,
    amended_digest: Option<String>,
}

struct Outcome {
    kind: String,
    reference: String,
    reason: Option<String>,
    digest: Option<String>,
}

struct Completion {
    outcomes: HashMap<String, Vec<Outcome>>,
    comments: HashMap<String, Vec<Stored>>,
    by_id: HashMap<String, (String, String)>,
    phases: HashMap<String, Phase>,
    open: HashSet<String>,
    open_sources: HashSet<String>,
    resolutions: HashSet<String>,
}

fn closed(state: Asking) -> bool {
    matches!(
        state,
        Asking::Answered | Asking::Withdrawn | Asking::Superseded
    )
}

fn ordinary(kind: &str) -> bool {
    !matches!(kind, "report_notice" | "wait_notice" | "landing_review")
}

fn is_decision(id: &str, questions: &[QuestionView]) -> bool {
    questions.iter().any(|q| {
        q.answer.as_deref() == Some(id)
            || q.question.recognition.as_ref().is_some_and(|r| {
                r.reviewed
                    .as_ref()
                    .is_some_and(|v| v.iter().any(|item| item == id))
                    || r.status_comment.as_deref() == Some(id)
            })
            || (q.question.id == id && q.question.recognition.is_some())
    })
}

fn is_question(id: &str, questions: &[QuestionView]) -> bool {
    questions.iter().any(|q| {
        q.question.id == id
            || q.answer.as_deref() == Some(id)
            || q.question.recognition.as_ref().is_some_and(|r| {
                r.status_comment.as_deref() == Some(id)
                    || r.reviewed
                        .as_ref()
                        .is_some_and(|v| v.iter().any(|item| item == id))
            })
    })
}

fn applies(comment: &Stored, outcome: &Outcome) -> bool {
    match &comment.amended_digest {
        None => true,
        Some(digest) => outcome.digest.as_deref() == Some(digest.as_str()),
    }
}

impl Completion {
    fn load(db: &Connection, tasks: &[Task]) -> Result<Self> {
        let mut outcomes = HashMap::<String, Vec<Outcome>>::new();
        let mut query = db.prepare(
            "SELECT o.source,o.kind,o.reference,o.reason,
             COALESCE(json_extract(r.request,'$.command.reply_digest'),
                      json_extract(r.request,'$.command.digest'),
                      (SELECT p.source_digest FROM workspace_promises p WHERE p.id=o.id))
             FROM workspace_message_outcomes o LEFT JOIN workspace_requests r ON r.key=o.id
             ORDER BY o.rowid",
        )?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            let source: String = row.get(0)?;
            outcomes.entry(source).or_default().push(Outcome {
                kind: row.get(1)?,
                reference: row.get(2)?,
                reason: row.get(3)?,
                digest: row.get(4)?,
            });
        }
        let mut open = HashSet::new();
        let mut open_sources = HashSet::new();
        let mut resolutions = HashSet::new();
        let mut promises = db.prepare("SELECT id,source,resolution FROM workspace_promises")?;
        let mut rows = promises.query([])?;
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            let source: String = row.get(1)?;
            let resolution: Option<String> = row.get(2)?;
            if let Some(resolution) = resolution {
                resolutions.insert(resolution);
            } else {
                open.insert(id);
                open_sources.insert(source);
            }
        }
        let mut comments = HashMap::<String, Vec<Stored>>::new();
        let mut by_id = HashMap::new();
        let mut query = db.prepare(
            "SELECT c.id,c.thread,c.sequence,c.actor,
                    COALESCE(json_extract(c.source,'$.kind'),'message'),
                    COALESCE((SELECT r.sequence FROM workspace_requests r WHERE r.key=c.id),c.sequence),
                    COALESCE((SELECT r.sequence FROM workspace_requests r JOIN workspace_amendments a ON a.id=r.key
                              WHERE a.comment=c.id ORDER BY a.sequence DESC LIMIT 1),
                             (SELECT r.sequence FROM workspace_requests r WHERE r.key=c.id),c.sequence),
                    (SELECT a.digest FROM workspace_amendments a WHERE a.comment=c.id ORDER BY a.sequence DESC LIMIT 1)
             FROM workspace_comments c JOIN workspace_threads t ON t.id=c.thread
             WHERE json_extract(t.target,'$.kind')!='task' ORDER BY c.sequence",
        )?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            let thread: String = row.get(1)?;
            let actor: String = row.get(3)?;
            let stored = Stored {
                id: id.clone(),
                actor: actor.clone(),
                sequence: row.get(2)?,
                request_sequence: row.get(5)?,
                version: row.get(6)?,
                kind: row.get(4)?,
                amended_digest: row.get(7)?,
            };
            by_id.insert(id, (thread.clone(), actor));
            comments.entry(thread).or_default().push(stored);
        }
        let phases = tasks
            .iter()
            .map(|task| (task.id.clone(), task.state.phase))
            .collect();
        Ok(Self {
            outcomes,
            comments,
            by_id,
            phases,
            open,
            open_sources,
            resolutions,
        })
    }

    fn handled(&self, outcome: &Outcome) -> bool {
        let present = !self.open.contains(outcome.reference.as_str())
            && match outcome.kind.as_str() {
                "answered" | "declined" => self
                    .by_id
                    .get(outcome.reference.as_str())
                    .is_some_and(|(_, actor)| actor != "commander"),
                "resolved" => !outcome.reference.trim().is_empty(),
                "work" => self.phases.contains_key(outcome.reference.as_str()),
                _ => false,
            };
        let finished = outcome.kind == "work"
            && self
                .phases
                .get(outcome.reference.as_str())
                .is_some_and(|phase| super::generated::finished(*phase));
        let reasoned = outcome
            .reason
            .as_deref()
            .is_some_and(|reason| !reason.trim().is_empty());
        present
            && match outcome.kind.as_str() {
                "answered" => true,
                "declined" | "resolved" => reasoned,
                "work" => finished,
                _ => false,
            }
    }

    fn taskless(&self, thread: &str, questions: &[QuestionView]) -> bool {
        let Some(comments) = self.comments.get(thread) else {
            return false;
        };
        if questions
            .iter()
            .any(|q| q.question.thread == thread && !closed(q.state))
        {
            return false;
        }
        let mut requests: Vec<&Stored> = comments
            .iter()
            .filter(|c| c.actor == "commander" && ordinary(&c.kind))
            .collect();
        if requests.is_empty() {
            return false;
        }
        requests.sort_by_key(|c| c.version);
        let mut allowed = HashSet::new();
        for (at, request) in requests.iter().enumerate() {
            if self.open_sources.contains(&request.id) {
                return false;
            }
            if is_decision(&request.id, questions) {
                continue;
            }
            if is_question(&request.id, questions) {
                let Some(question) = questions.iter().find(|q| q.question.id == request.id) else {
                    return false;
                };
                if request.actor == "commander" && !closed(question.state) {
                    return false;
                }
                continue;
            }
            let rows = self
                .outcomes
                .get(&request.id)
                .map(|rows| rows.as_slice())
                .unwrap_or(&[]);
            if rows.iter().any(|row| {
                row.kind == "work"
                    && !self
                        .phases
                        .get(row.reference.as_str())
                        .is_some_and(|phase| super::generated::finished(*phase))
            }) {
                return false;
            }
            let current: Vec<&Outcome> = rows.iter().filter(|row| applies(request, row)).collect();
            if !current.is_empty() {
                for row in current {
                    if !self.handled(row) {
                        return false;
                    }
                    if matches!(row.kind.as_str(), "answered" | "declined") {
                        allowed.insert(row.reference.clone());
                    }
                }
                continue;
            }
            let next = requests
                .get(at + 1)
                .map(|row| row.version)
                .unwrap_or(i64::MAX);
            let reply = comments.iter().find(|c| {
                c.actor != "commander"
                    && c.actor != "controller"
                    && ordinary(&c.kind)
                    && c.request_sequence > request.version
                    && c.request_sequence < next
                    && !is_question(&c.id, questions)
            });
            let Some(reply) = reply else {
                return false;
            };
            allowed.insert(reply.id.clone());
        }
        let latest = comments
            .iter()
            .filter(|c| c.actor != "controller" && ordinary(&c.kind))
            .max_by_key(|c| c.sequence);
        let Some(latest) = latest else {
            return false;
        };
        if latest.actor == "commander" {
            return true;
        }
        if allowed.contains(&latest.id)
            || self.resolutions.contains(&latest.id)
            || is_decision(&latest.id, questions)
        {
            return true;
        }
        if is_question(&latest.id, questions) {
            return questions.iter().any(|q| {
                (q.question.id == latest.id || q.answer.as_deref() == Some(&latest.id))
                    && closed(q.state)
            });
        }
        false
    }
}

pub(crate) fn taskless_done(
    db: &Connection,
    tasks: &[Task],
    visible: &[Thread],
    every: &[Thread],
    viewer: Option<&str>,
) -> Result<HashMap<String, bool>> {
    let taskless = |thread: &&Thread| !matches!(thread.target, Target::Task { .. });
    if viewer != Some("commander") || !visible.iter().any(|thread| taskless(&thread)) {
        return Ok(HashMap::new());
    }
    let asked = conversation::questions(db, every, None)?;
    let completion = Completion::load(db, tasks)?;
    Ok(visible
        .iter()
        .filter(taskless)
        .map(|thread| (thread.id.clone(), completion.taskless(&thread.id, &asked)))
        .collect())
}

pub(crate) fn mark_done(threads: &mut [ThreadView], done: &HashMap<String, bool>) {
    for view in threads {
        if let Some(done) = done.get(&view.thread.id) {
            view.done = Some(*done);
        }
    }
}
