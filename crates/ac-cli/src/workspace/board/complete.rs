use super::super::drafts::generated as compose;
use super::*;
use crate::journal::generated::Phase;
use crate::journal::types::Task;
use rusqlite::Connection;
use std::collections::{HashMap, HashSet};

struct Outcome {
    kind: String,
    reference: String,
    reason: Option<String>,
    digest: Option<String>,
}

pub(crate) struct Completion {
    outcomes: HashMap<String, Vec<Outcome>>,
    phases: HashMap<String, Phase>,
    open_tasks: HashSet<String>,
    mains: HashSet<String>,
    engines: HashMap<String, String>,
    sessions: HashMap<String, String>,
    thread_tasks: HashMap<String, String>,
}

fn is_decision(comment: &Comment, questions: &[QuestionView]) -> bool {
    questions.iter().any(|q| {
        q.answer.as_deref() == Some(comment.id.as_str())
            || q.question.recognition.as_ref().is_some_and(|r| {
                r.reviewed
                    .as_ref()
                    .is_some_and(|v| v.iter().any(|id| id == &comment.id))
                    || r.status_comment.as_deref() == Some(comment.id.as_str())
            })
            || (q.question.id == comment.id && q.question.recognition.is_some())
    })
}

fn is_question_body(comment: &Comment, questions: &[QuestionView]) -> bool {
    questions.iter().any(|q| q.question.id == comment.id)
}

fn answer_id(id: &str, questions: &[QuestionView]) -> bool {
    questions.iter().any(|q| {
        q.answer.as_deref() == Some(id)
            || q.question.recognition.as_ref().is_some_and(|r| {
                r.reviewed
                    .as_ref()
                    .is_some_and(|v| v.iter().any(|item| item == id))
                    || r.status_comment.as_deref() == Some(id)
            })
    })
}

fn ordinary(comment: &Comment) -> bool {
    comment.actor != "controller"
        && !comment.landing_review
        && !matches!(
            comment.source_kind.as_str(),
            "report_notice" | "wait_notice" | "landing_review"
        )
}

fn first_ordinary(thread: &str, comments: &[Comment]) -> Option<String> {
    comments
        .iter()
        .find(|c| c.thread == thread && ordinary(c))
        .map(|c| c.id.clone())
}

fn applies(comment: &Comment, outcome: &Outcome) -> bool {
    match &comment.amended {
        None => true,
        Some(amended) => outcome.digest.as_deref() == Some(amended.digest.as_str()),
    }
}

impl Completion {
    pub(crate) fn load(db: &Connection, tasks: &[Task]) -> Result<Self> {
        let mut outcomes: HashMap<String, Vec<Outcome>> = HashMap::new();
        let mut stmt = db.prepare(
            "SELECT o.source,o.kind,o.reference,o.reason,
             COALESCE(json_extract(r.request,'$.command.reply_digest'),json_extract(r.request,'$.command.digest'),
                      (SELECT p.source_digest FROM workspace_promises p WHERE p.id=o.id))
             FROM workspace_message_outcomes o LEFT JOIN workspace_requests r ON r.key=o.id
             ORDER BY o.rowid",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                Outcome {
                    kind: r.get(1)?,
                    reference: r.get(2)?,
                    reason: r.get(3)?,
                    digest: r.get(4)?,
                },
            ))
        })?;
        for row in rows {
            let (source, outcome) = row?;
            outcomes.entry(source).or_default().push(outcome);
        }
        let mut mains = HashSet::new();
        let mut commissions =
            db.prepare("SELECT document FROM workspace_commissions WHERE role='main'")?;
        let docs = commissions.query_map([], |r| r.get::<_, String>(0))?;
        for doc in docs {
            let value: serde_json::Value = serde_json::from_str(&doc?)?;
            if let Some(session) = value["session"].as_str() {
                mains.insert(session.to_owned());
            }
            if let Some(sessions) = value["sessions"].as_array() {
                for session in sessions.iter().filter_map(|s| s.as_str()) {
                    mains.insert(session.to_owned());
                }
            }
        }
        let engines: HashMap<String, String> = db
            .prepare("SELECT id,json_extract(document,'$.engine') FROM workspace_sessions WHERE json_extract(document,'$.engine') IS NOT NULL")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let sessions: HashMap<String, String> = db
            .prepare("SELECT id,session FROM workspace_threads WHERE session IS NOT NULL")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let thread_tasks: HashMap<String, String> = db
            .prepare("SELECT id,json_extract(target,'$.id') FROM workspace_threads WHERE json_extract(target,'$.kind')='task' AND json_extract(target,'$.id') IS NOT NULL")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let phases = tasks
            .iter()
            .map(|task| (task.id.clone(), task.state.phase))
            .collect();
        let open_tasks = tasks
            .iter()
            .filter(|task| task.reference.is_none())
            .map(|task| task.id.clone())
            .collect();
        Ok(Self {
            outcomes,
            phases,
            open_tasks,
            mains,
            engines,
            sessions,
            thread_tasks,
        })
    }

    pub(crate) fn attribute(&self, comments: &mut [Comment], questions: &[QuestionView]) {
        let comment_ids: HashSet<String> = comments.iter().map(|c| c.id.clone()).collect();
        let mut referenced = HashSet::new();
        for outcomes in self.outcomes.values() {
            for outcome in outcomes {
                if comment_ids.contains(&outcome.reference) {
                    referenced.insert(outcome.reference.clone());
                }
            }
        }
        let mut by_thread: HashMap<String, Vec<usize>> = HashMap::new();
        for (index, comment) in comments.iter().enumerate() {
            by_thread
                .entry(comment.thread.clone())
                .or_default()
                .push(index);
        }
        for (thread, indexes) in by_thread {
            let first = first_ordinary(&thread, comments);
            let open_task_thread = self
                .thread_tasks
                .get(&thread)
                .is_some_and(|task| self.open_tasks.contains(task));
            let mut responders = self.mains.clone();
            if let Some(session) = self.sessions.get(&thread) {
                responders.insert(session.clone());
            }
            let mut pending: Option<String> = None;
            for index in indexes {
                let id = comments[index].id.clone();
                if comments[index].actor == "commander" {
                    pending = None;
                    if is_decision(&comments[index], questions)
                        || is_question_body(&comments[index], questions)
                        || (open_task_thread && first.as_deref() == Some(id.as_str()))
                    {
                        continue;
                    }
                    if comments[index].amended.is_some() || self.outcomes.contains_key(&id) {
                        continue;
                    }
                    pending = Some(id);
                    continue;
                }
                let Some(target) = pending.clone() else {
                    continue;
                };
                let candidate = &comments[index];
                let allowed = candidate.actor != "controller"
                    && responders.contains(&candidate.actor)
                    && !matches!(
                        self.engines.get(&candidate.actor).map(String::as_str),
                        Some("watch" | "systemd" | "grok")
                    )
                    && candidate.source_kind == "message"
                    && !candidate.landing_review
                    && candidate.report.is_none()
                    && !is_question_body(candidate, questions)
                    && !answer_id(&candidate.id, questions)
                    && !referenced.contains(&candidate.id)
                    && !candidate.id.starts_with("auto-close-")
                    && !candidate.id.starts_with("duty-occurrence-")
                    && !candidate.id.starts_with("premortem-")
                    && !candidate.id.starts_with("main-pm-")
                    && !candidate.id.starts_with("landing-review-");
                if allowed {
                    comments[index].reply_to = Some(target);
                }
            }
        }
    }

    fn handled(&self, thread: &str, outcome: &Outcome, comments: &[Comment]) -> bool {
        let present = match outcome.kind.as_str() {
            "answered" | "declined" => comments
                .iter()
                .any(|c| c.thread == thread && c.id == outcome.reference && c.actor != "commander"),
            "resolved" => !outcome.reference.trim().is_empty(),
            "work" => self.phases.contains_key(&outcome.reference),
            _ => false,
        };
        let task_finished = outcome.kind == "work"
            && self
                .phases
                .get(&outcome.reference)
                .is_some_and(|phase| super::generated::finished(*phase));
        let reasoned = outcome
            .reason
            .as_deref()
            .is_some_and(|reason| !reason.trim().is_empty());
        compose::outcome_handled(&outcome.kind, true, present, task_finished, reasoned)
    }

    fn settled(
        &self,
        thread: &str,
        comment: &Comment,
        first: Option<&str>,
        task: Option<&Task>,
        comments: &[Comment],
        questions: &[QuestionView],
    ) -> bool {
        if is_decision(comment, questions) {
            return true;
        }
        if is_question_body(comment, questions) {
            if comment.actor == "commander" {
                return questions
                    .iter()
                    .find(|q| q.question.id == comment.id)
                    .is_some_and(|q| {
                        matches!(
                            q.state,
                            super::generated::Asking::Answered
                                | super::generated::Asking::Withdrawn
                                | super::generated::Asking::Superseded
                        )
                    });
            }
            return false;
        }
        if let Some(task) = task
            && task.reference.is_none()
            && first == Some(comment.id.as_str())
            && comment.actor == "commander"
            && comment.amended.is_none()
        {
            return super::generated::finished(task.state.phase);
        }
        let current: Vec<&Outcome> = self
            .outcomes
            .get(&comment.id)
            .map(|rows| rows.iter().filter(|row| applies(comment, row)).collect())
            .unwrap_or_default();
        if !current.is_empty() {
            return current
                .iter()
                .all(|outcome| self.handled(thread, outcome, comments));
        }
        comment.amended.is_none()
            && comments
                .iter()
                .any(|reply| reply.reply_to.as_deref() == Some(comment.id.as_str()))
    }

    pub(crate) fn finished(
        &self,
        thread: &str,
        task: Option<&Task>,
        comments: &[Comment],
        questions: &[QuestionView],
    ) -> bool {
        let first = first_ordinary(thread, comments);
        let requests: Vec<&Comment> = comments
            .iter()
            .filter(|c| c.thread == thread && c.actor == "commander" && !c.landing_review)
            .collect();
        let settled = requests.iter().all(|comment| {
            self.settled(thread, comment, first.as_deref(), task, comments, questions)
        });
        match task {
            Some(task) => super::generated::finished(task.state.phase) && settled,
            None => !requests.is_empty() && settled,
        }
    }
}
