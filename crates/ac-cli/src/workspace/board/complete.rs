use super::super::drafts::generated as compose;
use super::super::promises::{MessageOutcome as Outcome, Promise};
use super::*;
use crate::journal::generated::Phase;
use crate::journal::types::Task;
use std::collections::{HashMap, HashSet};

pub(crate) struct Completion<'a> {
    outcomes: HashMap<&'a str, Vec<&'a Outcome>>,
    phases: HashMap<&'a str, Phase>,
    open: HashSet<&'a str>,
    open_sources: HashSet<&'a str>,
}

fn is_decision(comment: &Comment, questions: &[QuestionView]) -> bool {
    questions
        .iter()
        .any(|q| q.answer.as_deref() == Some(comment.id.as_str()))
}

fn is_question_body(comment: &Comment, questions: &[QuestionView]) -> bool {
    questions.iter().any(|q| q.question.id == comment.id)
}

fn applies(comment: &Comment, outcome: &Outcome) -> bool {
    match &comment.amended {
        None => true,
        Some(amended) => outcome.digest.as_deref() == Some(amended.digest.as_str()),
    }
}

impl<'a> Completion<'a> {
    pub(crate) fn new(rows: &'a [Outcome], tasks: &'a [Task], promises: &'a [Promise]) -> Self {
        let mut outcomes = HashMap::<_, Vec<_>>::new();
        for row in rows {
            outcomes.entry(row.source.as_str()).or_default().push(row);
        }
        Self {
            outcomes,
            phases: tasks
                .iter()
                .map(|t| (t.id.as_str(), t.state.phase))
                .collect(),
            open: promises
                .iter()
                .filter(|p| p.status == "open")
                .map(|p| p.id.as_str())
                .collect(),
            open_sources: promises
                .iter()
                .filter(|p| p.status == "open")
                .map(|p| p.source())
                .collect(),
        }
    }

    fn finished_work(&self, outcome: &Outcome) -> bool {
        outcome.kind == "work"
            && self
                .phases
                .get(outcome.reference.as_str())
                .is_some_and(|phase| super::generated::finished(*phase))
    }

    fn handled(&self, outcome: &Outcome, comments: &[&Comment]) -> bool {
        let present = !self.open.contains(outcome.reference.as_str())
            && match outcome.kind.as_str() {
                "answered" | "declined" => comments
                    .iter()
                    .any(|c| c.id == outcome.reference && c.actor != "commander"),
                "resolved" => !outcome.reference.trim().is_empty(),
                "work" => self.phases.contains_key(outcome.reference.as_str()),
                _ => false,
            };
        let reasoned = outcome
            .reason
            .as_deref()
            .is_some_and(|reason| !reason.trim().is_empty());
        compose::outcome_handled(
            &outcome.kind,
            true,
            present,
            self.finished_work(outcome),
            reasoned,
        )
    }

    fn settled(
        &self,
        comment: &Comment,
        task: Option<&Task>,
        comments: &[&Comment],
        questions: &[QuestionView],
    ) -> bool {
        let rows = self.outcomes.get(comment.id.as_str()).into_iter().flatten();
        // Editing changes what answers the request, but cannot end work already started.
        if self.open_sources.contains(comment.id.as_str())
            || rows
                .clone()
                .any(|row| row.kind == "work" && !self.finished_work(row))
        {
            return false;
        }
        let mut current = rows.filter(|row| applies(comment, row));
        if is_decision(comment, questions) {
            return current.all(|row| self.handled(row, comments));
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
        let opening = task.is_some_and(|t| comment.opens_task.as_deref() == Some(t.id.as_str()))
            && comment.amended.is_none();
        let mut current = current.peekable();
        (opening || current.peek().is_some()) && current.all(|row| self.handled(row, comments))
    }

    pub(crate) fn finished(
        &self,
        task: Option<&Task>,
        comments: &[&Comment],
        questions: &[QuestionView],
    ) -> bool {
        let requests: Vec<&Comment> = comments
            .iter()
            .copied()
            .filter(|c| c.actor == "commander" && !c.landing_review)
            .collect();
        let settled = requests
            .iter()
            .all(|comment| self.settled(comment, task, comments, questions));
        match task {
            Some(task) => super::generated::finished(task.state.phase) && settled,
            None => !requests.is_empty() && settled,
        }
    }
}
