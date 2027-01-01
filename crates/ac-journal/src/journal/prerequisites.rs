use super::{
    Result,
    generated::{self, Phase},
    types::{Outcome, Prerequisite, Report, Task},
};

pub const LIMIT: usize = 8;
pub fn current_wait(task: &Task) -> Option<&Report> {
    if task.state.phase != Phase::Waiting {
        return None;
    }
    let id = task.latest_report.as_deref()?;
    task.reports.iter().find(|r| r.id == id)
}
pub fn among<'a>(tasks: &'a [Task]) -> impl Fn(&str) -> Option<&'a Task> {
    |id| tasks.iter().find(|t| t.id == id)
}
pub fn decoded(tasks: &[serde_json::Value]) -> Vec<Task> {
    let read = |t: &serde_json::Value| serde_json::from_value(t.clone()).ok();
    tasks.iter().filter_map(read).collect()
}
pub fn named(db: &rusqlite::Connection, task: &Task) -> Result<Vec<Task>> {
    let ids: Vec<&str> = holds(task)
        .flat_map(|w| &w.after)
        .map(|p| p.task.as_str())
        .collect();
    super::documents::query(
        db,
        "SELECT document FROM tasks WHERE id IN (SELECT value FROM json_each(?1))",
        [serde_json::to_string(&ids)?],
    )
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
    Met,
    Open(Phase),
    Revised,
    Cancelled,
    Missing,
}
pub fn standing(prerequisite: &Prerequisite, current: Option<&Task>) -> Standing {
    let Some(task) = current else {
        return Standing::Missing;
    };
    let goal = task.requirements().mission_revision;
    let same_goal = task
        .revisions
        .iter()
        .any(|r| r.revision == prerequisite.revision && r.mission_revision == goal);
    match task.state.phase {
        Phase::Cancelled => Standing::Cancelled,
        _ if !same_goal || !task.unchanged_since(prerequisite.revision) => Standing::Revised,
        Phase::Accepted => Standing::Met,
        phase => Standing::Open(phase),
    }
}
fn met<'a>(wait: &Report, lookup: &impl Fn(&str) -> Option<&'a Task>) -> bool {
    generated::prerequisites_met(
        &wait
            .after
            .iter()
            .map(|p| standing(p, lookup(&p.task)) == Standing::Met)
            .collect::<Vec<_>>(),
    )
}
pub fn holds(task: &Task) -> impl Iterator<Item = &Report> {
    task.reports.iter().filter(|r| {
        task.state.phase == Phase::Waiting
            && task.current_sortie.as_ref() == Some(&r.sortie)
            && !r.after.is_empty()
    })
}
pub fn unheld<'a>(task: &Task, lookup: impl Fn(&str) -> Option<&'a Task>) -> bool {
    holds(task).all(|wait| met(wait, &lookup))
}
pub fn released<'a>(task: &Task, lookup: impl Fn(&str) -> Option<&'a Task>) -> bool {
    current_wait(task).is_some_and(|wait| {
        wait.outcome == Outcome::Waiting
            && !wait.after.is_empty()
            && wait.question.is_none()
            && met(wait, &lookup)
            && unheld(task, &lookup)
    })
}
pub fn message_continues<'a>(task: &Task, lookup: impl Fn(&str) -> Option<&'a Task>) -> bool {
    current_wait(task).is_some_and(|w| w.after.is_empty() && w.question.is_none())
        && unheld(task, lookup)
}
pub fn message_continues_now(db: &rusqlite::Connection, task: &Task) -> Result<bool> {
    Ok(message_continues(task, among(&named(db, task)?)))
}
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
        return Err("An uncertain wait needs a decision, so it cannot name prerequisites in after; omit after".into());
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
        for wait in holds(&task) {
            for p in &wait.after {
                let mut next = path.clone();
                next.push(p.task.clone());
                stack.push(next);
            }
        }
    }
    Ok(None)
}
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind", content = "task", rename_all = "snake_case")]
pub enum By {
    Member,
    Main,
    Task(String),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Next {
    pub text: String,
    pub by: By,
}
fn next(text: impl Into<String>, by: By) -> Option<Next> {
    Some(Next {
        text: text.into(),
        by,
    })
}
#[rustfmt::skip]
pub fn returned_at_revision(task: &Task) -> bool {
    task.reports.iter().skip(task.reports.iter().rposition(|r| r.outcome == Outcome::Delivered && r.basis.revision == task.state.revision).map_or(0, |at| at + 1)).any(|r| r.outcome == Outcome::Returned && r.basis.revision == task.state.revision)
}
pub fn next_step<'a>(task: &Task, lookup: impl Fn(&str) -> Option<&'a Task>) -> Option<Next> {
    let wait = current_wait(task)?;
    let uncertain = wait.outcome == Outcome::Uncertain;
    if uncertain && unheld(task, &lookup) {
        return next("Uncertain wait · main decides", By::Main);
    }
    if wait.question.is_some() && unheld(task, &lookup) {
        return next(
            "Waits on its own question · the answer resumes it",
            By::Main,
        );
    }
    if holds(task).next().is_none() {
        if wait.commit.is_some() || task.saved_commit().is_some() {
            return next("Waits on saved commit · main checks its result", By::Main);
        }
        if returned_at_revision(task) {
            return next(
                "Returned twice without a recorded counterpart · main decides",
                By::Main,
            );
        }
        return next(
            "Waits on an unrecorded condition · main checks and reassigns",
            By::Main,
        );
    }
    if released(task, &lookup) {
        return next("Prerequisites accepted · any member resumes it", By::Member);
    }
    let mut by = None;
    let mut held: Vec<String> = Vec::new();
    let mut seen = Vec::new();
    for p in holds(task).flat_map(|w| &w.after) {
        let found = lookup(&p.task);
        let name = found
            .and_then(|task| task.revisions.last())
            .map_or(p.task.as_str(), |revision| revision.title.as_str());
        let (text, owner) = match standing(p, found) {
            Standing::Met => continue,
            Standing::Open(phase) => (
                format!("waits for {name} · {phase:?}"),
                By::Task(p.task.clone()),
            ),
            Standing::Revised => (
                format!("{name} revised since the wait · main decides"),
                By::Main,
            ),
            Standing::Cancelled => (format!("{name} cancelled · main decides"), By::Main),
            Standing::Missing => (format!("{name} missing · main decides"), By::Main),
        };
        if by.is_none() || owner == By::Main {
            by = Some(owner);
        }
        if !seen.contains(&(&p.task, text.clone())) {
            seen.push((&p.task, text.clone()));
            held.push(text);
        }
    }
    if held.is_empty() {
        return next(
            "Waits are held with no open prerequisite · main decides",
            By::Main,
        );
    }
    let mut step = held.join("; ");
    if uncertain {
        step.push_str("; then main decides the uncertain wait");
    }
    if let Some(first) = step.get(..1) {
        step = first.to_uppercase() + &step[1..];
    }
    next(step, by.unwrap_or(By::Main))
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
        for n in 2..=revision {
            let mut next = task.requirements().clone();
            next.revision = n;
            next.requirements = format!("1. Counterexample: x{n}");
            task.revisions.push(next);
        }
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
            question: None,
            recorded_at: "2026-12-21T00:00:00Z".into(),
        });
        t.latest_report = Some(format!("{id}-wait"));
        t.current_sortie = Some("s".into());
        t
    }
    #[test]
    fn only_acceptance_at_the_recorded_revision_releases_a_plain_wait() {
        let w = waiting("w", &[("p", 1), ("q", 1)], Outcome::Waiting);
        let at = |p: Option<(Phase, u64)>, q: Option<(Phase, u64)>| {
            [("p", p), ("q", q)]
                .into_iter()
                .filter_map(|(id, now)| now.map(|(phase, revision)| task(id, phase, revision)))
                .collect::<Vec<_>>()
        };
        let accepted = Some((Phase::Accepted, 1));
        assert!(released(&w, among(&at(accepted, accepted))));
        assert!(!released(
            &w,
            among(&at(accepted, Some((Phase::Reported, 1))))
        ));
        assert!(!released(
            &w,
            among(&at(accepted, Some((Phase::Accepted, 2))))
        ));
        assert!(!released(&w, among(&at(accepted, None))));
        assert!(!released(
            &waiting("w", &[("p", 1)], Outcome::Uncertain),
            among(&at(accepted, accepted))
        ));
        assert!(!released(
            &waiting("w", &[], Outcome::Waiting),
            among(&at(accepted, accepted))
        ));
        let step = |task: &Task, p, q| {
            let n = next_step(task, among(&at(p, q))).unwrap();
            (n.text, n.by)
        };
        let main = |text: &str| (text.to_owned(), By::Main);
        let mut same = at(Some((Phase::Running, 1)), Some((Phase::Running, 1)));
        same.iter_mut()
            .for_each(|t| t.revisions[0].title = "Same".into());
        assert_eq!(
            next_step(&w, among(&same)).unwrap().text,
            "Waits for Same · Running; waits for Same · Running"
        );
        assert_eq!(
            step(&w, accepted, Some((Phase::Accepted, 2))),
            main("Q revised since the wait · main decides")
        );
        assert_eq!(
            step(&w, accepted, Some((Phase::Reported, 1))),
            ("Waits for q · Reported".to_owned(), By::Task("q".into()))
        );
        assert_eq!(
            step(&w, Some((Phase::Running, 1)), Some((Phase::Cancelled, 1))),
            main("Waits for p · Running; q cancelled · main decides")
        );
        assert_eq!(
            step(&w, accepted, accepted),
            (
                "Prerequisites accepted · any member resumes it".to_owned(),
                By::Member
            )
        );
        assert_eq!(
            step(&waiting("w", &[], Outcome::Waiting), None, None),
            main("Waits on an unrecorded condition · main checks and reassigns")
        );
        let mut question = waiting("w", &[], Outcome::Waiting);
        question.reports[0].question = Some("q".into());
        assert!(!message_continues(&question, among(&at(None, None))));
        assert!(message_continues(
            &waiting("w", &[], Outcome::Waiting),
            among(&at(None, None))
        ));
        assert_eq!(
            step(&waiting("w", &[], Outcome::Uncertain), None, None),
            main("Uncertain wait · main decides")
        );
        let mut rewaited = w.clone();
        let mut prose = rewaited.reports[0].clone();
        prose.id = "w-prose".into();
        prose.after.clear();
        rewaited.reports.push(prose);
        rewaited.latest_report = Some("w-prose".into());
        rewaited.current_sortie = Some("s".into());
        assert!(!unheld(&rewaited, among(&at(accepted, None))));
        assert!(unheld(&rewaited, among(&at(accepted, accepted))));
        assert!(!released(&rewaited, among(&at(accepted, accepted))));
        assert!(!unheld(&w, among(&at(accepted, None))));
        assert!(unheld(&w, among(&at(accepted, accepted))));
        assert!(unheld(
            &waiting("w", &[], Outcome::Waiting),
            among(&at(None, None))
        ));
    }
    #[test]
    fn a_new_title_releases_but_a_revised_goal_goes_to_main() {
        let w = waiting("w", &[("p", 1)], Outcome::Waiting);
        let mut p = task("p", Phase::Accepted, 2);
        p.revisions[1].requirements = p.revisions[0].requirements.clone();
        p.revisions[1].title = "New title".into();
        assert!(released(&w, among(&[p.clone()])));
        p.revisions[1].mission_revision = 2;
        assert!(!released(&w, among(&[p.clone()])));
        assert_eq!(next_step(&w, among(&[p])).unwrap().by, By::Main);
    }
    #[test]
    fn a_repeated_wait_keeps_every_hold_visible_and_in_the_cycle_check() {
        let mut a = waiting("a", &[("b", 1)], Outcome::Waiting);
        let mut second = a.reports[0].clone();
        second.id = "a-wait2".into();
        second.after = vec![Prerequisite {
            task: "c".into(),
            revision: 1,
        }];
        a.reports.push(second);
        a.latest_report = Some("a-wait2".into());
        let with = |b: Phase, revision| [task("b", b, revision), task("c", Phase::Accepted, 1)];
        let revised = with(Phase::Accepted, 2);
        let look = among(&revised);
        assert!(!released(&a, &look));
        let n = next_step(&a, look).unwrap();
        assert_eq!(
            (n.text.as_str(), n.by),
            ("B revised since the wait · main decides", By::Main)
        );
        let mut twice = a.clone();
        twice.reports[1].after[0].task = "b".into();
        twice.reports[1].after[0].revision = 2;
        let n = next_step(&twice, among(&with(Phase::Running, 2))).unwrap();
        let both = "B revised since the wait · main decides; waits for b · Running";
        assert_eq!(n.text, both);
        let mut unsure = a.clone();
        unsure.reports[1].outcome = Outcome::Uncertain;
        let reported = with(Phase::Reported, 1);
        let n = next_step(&unsure, among(&reported)).unwrap();
        assert_eq!(
            (n.text.as_str(), n.by),
            (
                "Waits for b · Reported; then main decides the uncertain wait",
                By::Task("b".into())
            )
        );
        let met = with(Phase::Accepted, 1);
        let n = next_step(&unsure, among(&met)).unwrap();
        assert_eq!(
            (n.text.as_str(), n.by),
            ("Uncertain wait · main decides", By::Main)
        );
        let tasks = [a.clone()];
        let load = |id: &str| Ok(tasks.iter().find(|t| t.id == id).cloned());
        let b = task("b", Phase::Running, 1);
        let named = ["a".to_owned()];
        let error = record(&b, &named, false, load).unwrap_err().to_string();
        assert!(error.contains("b → a → b"), "{error}");
    }
    #[test]
    #[rustfmt::skip]
    fn a_wait_refuses_what_could_never_release() {
        let w = task("w", Phase::Running, 1);
        let tasks = [
            task("p", Phase::Running, 3),
            task("gone", Phase::Cancelled, 1),
            waiting("b", &[("c", 1)], Outcome::Waiting),
            waiting("c", &[("w", 1)], Outcome::Waiting),
        ];
        let load = |id: &str| Ok(tasks.iter().find(|t| t.id == id).cloned());
        let many: Vec<String> = (0..LIMIT).map(|n| format!("t{n}")).collect();
        let open = |id: &str| Ok(Some(task(id, Phase::Running, 1)));
        assert_eq!(record(&w, &many, false, open).unwrap().len(), LIMIT);
        let names = |ids: &[&str]| ids.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            record(&w, &names(&["p"]), false, load).unwrap(),
            [Prerequisite {
                task: "p".into(),
                revision: 3
            }]
        );
        for (named, uncertain, says) in [(names(&["p"]), true, "uncertain"), (names(&["w"]), false, "own task"), (names(&["p", "p"]), false, "more than once"), (names(&["missing"]), false, "No task"), (names(&["gone"]), false, "cancelled"), (names(&["b"]), false, "w → b → c → w"), (vec!["p".to_owned(); LIMIT + 1], false, "at most")] {
            let error = record(&w, &named, uncertain, load).unwrap_err().to_string();
            assert!(error.contains(says), "{error}");
        }
    }
}
