//! A wait's named prerequisite tasks: how the journal records them, whether they release the wait
//! to any member, and what still holds it. The take, cron's ready list, the board and the
//! premortem all read the release here, so they cannot disagree.
use super::{
    Result,
    generated::{self, Phase},
    types::{Outcome, Prerequisite, Report, Task},
};

/// The most tasks one wait may name.
pub const LIMIT: usize = 8;

/// The current wait of a waiting task: its latest report, when that is a plain wait.
pub fn current_wait(task: &Task) -> Option<&Report> {
    (task.state.phase == Phase::Waiting)
        .then(|| task.latest_report.as_deref())
        .flatten()
        .and_then(|id| task.reports.iter().find(|r| r.id == id))
}

/// How one named task stands against the revision the wait recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
    /// Accepted at the recorded revision.
    Met,
    /// Still open at the recorded revision: its phase says who moves next.
    Open(Phase),
    /// Revised since the wait, so its acceptance no longer confirms what the wait needed.
    Revised,
    Cancelled,
    /// No longer in the journal.
    Missing,
}

pub fn standing(prerequisite: &Prerequisite, current: Option<(Phase, u64)>) -> Standing {
    match current {
        None => Standing::Missing,
        Some((Phase::Cancelled, _)) => Standing::Cancelled,
        Some((_, revision)) if revision != prerequisite.revision => Standing::Revised,
        Some((Phase::Accepted, _)) => Standing::Met,
        Some((phase, _)) => Standing::Open(phase),
    }
}

/// Whether a waiting task's current wait is released: it is a plain wait that names at least
/// one task and each is accepted at the recorded revision (Lean `prerequisitesMet`). `lookup`
/// gives a task's current phase and revision.
pub fn released(task: &Task, lookup: impl Fn(&str) -> Option<(Phase, u64)>) -> bool {
    current_wait(task).is_some_and(|wait| {
        wait.outcome == Outcome::Waiting
            && generated::prerequisites_met(
                &wait
                    .after
                    .iter()
                    .map(|p| standing(p, lookup(&p.task)) == Standing::Met)
                    .collect::<Vec<_>>(),
            )
    })
}

/// Resolve the tasks a new wait names into recorded prerequisites, refusing what could never
/// release or would hold forever. `load` reads a task in the committing transaction.
pub fn record(
    waiter: &Task,
    named: &[String],
    uncertain: bool,
    load: impl Fn(&str) -> Result<Option<Task>>,
) -> Result<Vec<Prerequisite>> {
    if named.is_empty() {
        return Ok(Vec::new());
    }
    if uncertain {
        return Err("An uncertain wait needs a decision, so it cannot name prerequisites in after; send a plain wait or omit after".into());
    }
    if named.len() > LIMIT {
        return Err(format!("A wait names at most {LIMIT} prerequisite tasks").into());
    }
    let mut recorded: Vec<Prerequisite> = Vec::new();
    for id in named {
        if id == &waiter.id {
            return Err("A wait cannot name its own task in after".into());
        }
        if recorded.iter().any(|p| &p.task == id) {
            return Err(format!("A wait names {id} in after more than once").into());
        }
        let task = load(id)?.ok_or_else(|| format!("No task {id} to name in after"))?;
        if task.state.phase == Phase::Cancelled {
            return Err(format!("Task {id} is cancelled and can never release this wait").into());
        }
        recorded.push(Prerequisite {
            task: id.clone(),
            revision: task.state.revision,
        });
    }
    if let Some(path) = cycle(&waiter.id, &recorded, &load)? {
        return Err(format!(
            "Naming these tasks in after would make the waits hold each other forever: {}",
            path.join(" → ")
        )
        .into());
    }
    Ok(recorded)
}

/// A path from the waiter back to itself through the current waits' prerequisites, if any.
fn cycle(
    waiter: &str,
    after: &[Prerequisite],
    load: &impl Fn(&str) -> Result<Option<Task>>,
) -> Result<Option<Vec<String>>> {
    let mut seen = std::collections::HashSet::new();
    let mut stack: Vec<Vec<String>> = after
        .iter()
        .map(|p| vec![waiter.to_owned(), p.task.clone()])
        .collect();
    while let Some(path) = stack.pop() {
        let last = path.last().expect("a path has a task");
        if last == waiter {
            return Ok(Some(path));
        }
        if !seen.insert(last.clone()) {
            continue;
        }
        let Some(task) = load(last)? else { continue };
        if let Some(wait) = current_wait(&task) {
            for p in &wait.after {
                let mut next = path.clone();
                next.push(p.task.clone());
                stack.push(next);
            }
        }
    }
    Ok(None)
}

/// What a waiting task's board row says next, and who acts: a released wait is any member's
/// to take, an open prerequisite is its own row's, and anything else is main's to decide.
pub fn next_step(task: &Task, lookup: impl Fn(&str) -> Option<(Phase, u64)>) -> Option<String> {
    let wait = current_wait(task)?;
    if wait.after.is_empty() {
        return Some("Waits on an unrecorded condition · main checks and reassigns".into());
    }
    if released(task, &lookup) {
        return Some("Prerequisites accepted · any member resumes it".into());
    }
    if wait.outcome == Outcome::Uncertain {
        return Some("Uncertain wait · main decides".into());
    }
    let held: Vec<String> = wait
        .after
        .iter()
        .filter_map(|p| {
            let text = match standing(p, lookup(&p.task)) {
                Standing::Met => return None,
                Standing::Open(phase) => {
                    format!("waits for {} · {phase:?}", p.task)
                }
                Standing::Revised => format!("{} revised since the wait · main decides", p.task),
                Standing::Cancelled => format!("{} cancelled · main decides", p.task),
                Standing::Missing => format!("{} missing · main decides", p.task),
            };
            Some(text)
        })
        .collect();
    let mut step = held.join("; ");
    if let Some(first) = step.get(..1) {
        step = first.to_uppercase() + &step[1..];
    }
    Some(step)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::journal::types::{Expected, TaskRevision};

    fn task(id: &str, phase: Phase, revision: u64) -> Task {
        let mut task = Task::new(
            id.into(),
            "m".into(),
            TaskRevision {
                revision: 1,
                mission_revision: 1,
                title: id.into(),
                requirements: "1. Counterexample: x".into(),
                consumer: "c".into(),
                authority: "a".into(),
                reason: "r".into(),
                actor: "o".into(),
                recorded_at: "2026-12-21T00:00:00Z".into(),
            },
            None,
            None,
        );
        task.state.phase = phase;
        task.state.revision = revision;
        task
    }

    fn waiting(id: &str, after: &[(&str, u64)], outcome: Outcome) -> Task {
        let mut t = task(id, Phase::Waiting, 1);
        t.reports.push(Report {
            id: format!("{id}-wait"),
            sortie: "s".into(),
            basis: Expected {
                mission_revision: 1,
                revision: 1,
                generation: 1,
            },
            actor: "o".into(),
            outcome,
            summary: "r".into(),
            resume_when: Some("w".into()),
            evidence: vec![],
            commit: None,
            gate: None,
            after: after
                .iter()
                .map(|(task, revision)| Prerequisite {
                    task: (*task).into(),
                    revision: *revision,
                })
                .collect(),
            recorded_at: "2026-12-21T00:00:00Z".into(),
        });
        t.latest_report = Some(format!("{id}-wait"));
        t
    }

    #[test]
    fn only_acceptance_at_the_recorded_revision_releases_a_plain_wait() {
        let w = waiting("w", &[("p", 1), ("q", 1)], Outcome::Waiting);
        let at = |p: Option<(Phase, u64)>, q: Option<(Phase, u64)>| {
            move |id: &str| if id == "p" { p } else { q }
        };
        let accepted = Some((Phase::Accepted, 1));
        assert!(released(&w, at(accepted, accepted)));
        assert!(!released(&w, at(accepted, Some((Phase::Reported, 1)))));
        assert!(!released(&w, at(accepted, Some((Phase::Accepted, 2)))));
        assert!(!released(&w, at(accepted, None)));
        assert!(!released(
            &waiting("w", &[("p", 1)], Outcome::Uncertain),
            at(accepted, accepted)
        ));
        assert!(!released(
            &waiting("w", &[], Outcome::Waiting),
            at(accepted, accepted)
        ));
        assert_eq!(
            next_step(&w, at(accepted, Some((Phase::Accepted, 2)))).unwrap(),
            "Q revised since the wait · main decides"
        );
        assert_eq!(
            next_step(
                &w,
                at(Some((Phase::Running, 1)), Some((Phase::Cancelled, 1)))
            )
            .unwrap(),
            "Waits for p · Running; q cancelled · main decides"
        );
        assert_eq!(
            next_step(&w, at(accepted, accepted)).unwrap(),
            "Prerequisites accepted · any member resumes it"
        );
        assert_eq!(
            next_step(&waiting("w", &[], Outcome::Waiting), at(None, None)).unwrap(),
            "Waits on an unrecorded condition · main checks and reassigns"
        );
    }

    #[test]
    fn a_wait_refuses_what_could_never_release() {
        let w = task("w", Phase::Running, 1);
        let tasks = [
            task("p", Phase::Running, 3),
            task("gone", Phase::Cancelled, 1),
            waiting("b", &[("c", 1)], Outcome::Waiting),
            waiting("c", &[("w", 1)], Outcome::Waiting),
        ];
        let load = |id: &str| Ok(tasks.iter().find(|t| t.id == id).cloned());
        let names = |ids: &[&str]| ids.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            record(&w, &names(&["p"]), false, load).unwrap(),
            [Prerequisite {
                task: "p".into(),
                revision: 3
            }]
        );
        for (named, uncertain, says) in [
            (names(&["p"]), true, "uncertain"),
            (names(&["w"]), false, "own task"),
            (names(&["p", "p"]), false, "more than once"),
            (names(&["missing"]), false, "No task"),
            (names(&["gone"]), false, "cancelled"),
            (names(&["b"]), false, "w → b → c → w"),
            (vec!["p".to_owned(); LIMIT + 1], false, "at most"),
        ] {
            let error = record(&w, &named, uncertain, load).unwrap_err().to_string();
            assert!(error.contains(says), "{error}");
        }
    }
}
