use super::Goal;
use crate::board::threads::generated::Asking;
use crate::board::{
    threads::own_task,
    types::{Target, Thread},
};
use crate::journal::{
    generated::Phase,
    prerequisites::{self, By},
    types::{Outcome, Task},
};
use std::collections::{HashMap, HashSet};

impl super::GoalWork {
    pub(super) fn resumer_or(&self, session: Option<String>) -> Option<String> {
        match &self.resumer {
            Some(None) if self.resumes_by == Some(By::Main) => session,
            known => known.clone().unwrap_or(session),
        }
    }

    pub(super) fn explain_wait(
        &mut self,
        next: super::generated::Next,
        record: Option<&Task>,
        records: &HashMap<&str, &Task>,
    ) -> bool {
        let prose = record.is_some_and(|task| prose(task, records));
        self.why =
            if self.held && self.phase == Phase::Waiting || self.resumes_by.is_some() && !prose {
                Some(self.standing.clone())
            } else if next == super::generated::Next::Resume {
                record.and_then(|task| task.reports.last()?.resume_when.clone())
            } else {
                None
            };
        prose
    }
}

fn prose(task: &Task, records: &HashMap<&str, &Task>) -> bool {
    prerequisites::current_wait(task).is_some_and(|w| {
        w.after.is_empty()
            && w.question.is_none()
            && w.commit.is_none()
            && task.saved_commit().is_none()
            && !prerequisites::returned_at_revision(task)
            && w.outcome == Outcome::Waiting
    }) && prerequisites::unheld(task, |id| records.get(id).copied())
}

pub(super) fn object(target: &Target) -> Option<String> {
    match target {
        Target::Task { id } | Target::Mission { id } => Some(id.clone()),
        Target::Session { .. } | Target::Main | Target::Document { .. } => None,
    }
}

type Turns = HashMap<String, (Phase, Option<By>, bool)>;

pub(super) fn resolve<C>(
    goals: &mut [Goal],
    (asked, threads): (&[super::QuestionView], &[Thread<C>]),
    reviewers: &HashMap<String, String>,
    live: &Option<String>,
) -> HashMap<String, String> {
    let deciders = deciders(goals, asked, threads, live);
    let sessions = &threads
        .iter()
        .filter_map(|t| Some((own_task(t)?, t.session.clone())))
        .collect();
    let turns: Turns = goals
        .iter()
        .flat_map(|g| &g.work)
        .map(|w| (w.task.clone(), (w.phase, w.resumes_by.clone(), w.undecided)))
        .collect();
    for work in goals.iter_mut().flat_map(|g| g.work.iter_mut()) {
        work.resumer = work.resumes_by.as_ref().map(|by| match by {
            By::Member => None,
            By::Main => live.clone(),
            By::Task(id) => actor(id, &turns, sessions, (reviewers, &deciders), live),
        });
    }
    deciders
}

fn deciders<C>(
    goals: &[Goal],
    asked: &[super::QuestionView],
    threads: &[Thread<C>],
    live: &Option<String>,
) -> HashMap<String, String> {
    goals
        .iter()
        .flat_map(|g| &g.work)
        .filter(|w| w.undecided)
        .filter_map(|w| {
            let asked = deciding(&w.task, asked, threads)?;
            let who = match asked.state {
                Asking::Stale => live.clone()?,
                _ => asked.question.respondent.clone(),
            };
            Some((w.task.clone(), who))
        })
        .collect()
}

pub(super) fn holds<C>(q: &super::QuestionView, task: &str, threads: &[Thread<C>]) -> bool {
    let thread = threads.iter().find(|t| t.id == q.question.thread);
    thread.is_some_and(|thread| {
        let affects: Vec<_> = q.question.affects.iter().filter_map(object).collect();
        let target = object(&thread.target);
        crate::board::threads::generated::undecided(task, &target, &affects, q.state)
    })
}

pub fn live_question_id<C>(
    threads: &[Thread<C>],
    questions: &[super::QuestionView],
    task: &str,
) -> Option<String> {
    questions.iter().find_map(|q| {
        (matches!(q.state, Asking::Waiting | Asking::Yours) && holds(q, task, threads))
            .then(|| q.question.id.clone())
    })
}

pub fn live_question<C>(
    threads: &[Thread<C>],
    questions: &[super::QuestionView],
    task: &str,
) -> bool {
    live_question_id(threads, questions, task).is_some()
}

pub(super) fn deciding<'a, C>(
    task: &str,
    asked: &'a [super::QuestionView],
    threads: &[Thread<C>],
) -> Option<&'a super::QuestionView> {
    let about = asked.iter().filter(|q| holds(q, task, threads));
    about.min_by_key(|q| q.state == Asking::Stale)
}

fn actor<'a>(
    mut id: &'a str,
    turns: &'a Turns,
    sessions: &HashMap<&str, Option<String>>,
    (reviewers, deciders): (&HashMap<String, String>, &HashMap<String, String>),
    live: &Option<String>,
) -> Option<String> {
    let mut seen = HashSet::new();
    loop {
        if !seen.insert(id) {
            return live.clone();
        }
        return match turns.get(id) {
            Some((.., true)) => deciders.get(id).cloned().or_else(|| live.clone()),
            Some((Phase::Reported, ..)) => reviewers.get(id).cloned().or_else(|| live.clone()),
            Some((Phase::Ready, ..)) | Some((Phase::Waiting, Some(By::Member), _)) => None,
            Some((Phase::Waiting, Some(By::Task(next)), _)) => {
                id = next;
                continue;
            }
            Some((Phase::Waiting, Some(By::Main) | None, _)) => live.clone(),
            _ => sessions.get(id).cloned().flatten(),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turns(rows: &[(&str, Phase, Option<By>)]) -> Turns {
        rows.iter()
            .map(|(id, phase, by)| ((*id).into(), (*phase, by.clone(), false)))
            .collect()
    }

    #[test]
    fn a_waiting_prerequisite_is_followed_to_whoever_can_move_its_own_prerequisite() {
        let task = |id: &str| Some(By::Task(id.into()));
        let sessions: HashMap<&str, Option<String>> = [
            ("a", Some("worker-a".into())),
            ("b", Some("worker-b".into())),
            ("c", Some("worker-c".into())),
            ("d", Some("worker-d".into())),
        ]
        .into();
        let authorized: HashMap<String, String> = [("c".into(), "reviewer-r".into())].into();
        let live = Some("main".to_owned());
        let who = |rows: &[(&str, Phase, Option<By>)], id: &str, reviewers: &HashMap<_, _>| {
            actor(
                id,
                &turns(rows),
                &sessions,
                (reviewers, &HashMap::new()),
                &live,
            )
        };
        let chain = [
            ("a", Phase::Waiting, task("b")),
            ("b", Phase::Waiting, task("c")),
            ("c", Phase::Reported, None),
        ];
        assert_eq!(who(&chain, "b", &authorized), Some("reviewer-r".into()));
        assert_eq!(who(&chain, "b", &HashMap::new()), live);
        let deeper = |end: (Phase, Option<By>)| {
            [
                ("b", Phase::Waiting, task("c")),
                ("c", Phase::Waiting, task("d")),
                ("d", end.0, end.1),
            ]
        };
        let at = |end| who(&deeper(end), "b", &authorized);
        assert_eq!(at((Phase::Running, None)), Some("worker-d".into()));
        assert_eq!(at((Phase::Ready, None)), None);
        assert_eq!(at((Phase::Waiting, Some(By::Member))), None);
        assert_eq!(at((Phase::Waiting, Some(By::Main))), live);
        assert_eq!(at((Phase::Waiting, None)), live);
        let mut held = turns(&deeper((Phase::Waiting, None)));
        held.get_mut("d").unwrap().2 = true;
        let deciders: HashMap<String, String> = [("d".into(), "commander".into())].into();
        let asked = |t: &Turns| actor("b", t, &sessions, (&authorized, &deciders), &live);
        assert_eq!(asked(&held), Some("commander".into()));
        held.get_mut("d").unwrap().0 = Phase::Reported;
        assert_eq!(asked(&held), Some("commander".into()));
        let cycle = [
            ("b", Phase::Waiting, task("c")),
            ("c", Phase::Waiting, task("b")),
        ];
        assert_eq!(who(&cycle, "b", &authorized), live);
    }
}
