use super::Goal;
use crate::journal::{generated::Phase, prerequisites::By};
use std::collections::{HashMap, HashSet};

/// Each row's phase, its own next step's owner, and whether a pending question holds it.
type Turns = HashMap<String, (Phase, Option<By>, bool)>;

/// Names who can move each waiting row: nobody in particular for member pickup, the live main for a
/// decision, and for an open prerequisite whoever can move that prerequisite. A waiting
/// prerequisite is followed down its own chain, so A → B → C with C reported names C's reviewer,
/// never B's stopped worker. Every journal task has a goal row when the pulse runs, so the chain
/// never leaves `goals`; an unknown task falls back to its conversation's session.
pub(super) fn resolve(
    goals: &mut [Goal],
    sessions: &HashMap<&str, Option<String>>,
    reviewers: &HashMap<String, String>,
    deciders: &HashMap<String, String>,
    live: &Option<String>,
) {
    let turns: Turns = goals
        .iter()
        .flat_map(|g| &g.work)
        .map(|w| (w.task.clone(), (w.phase, w.resumes_by.clone(), w.undecided)))
        .collect();
    for work in goals.iter_mut().flat_map(|g| g.work.iter_mut()) {
        work.resumer = work.resumes_by.as_ref().map(|by| match by {
            By::Member => None,
            By::Main => live.clone(),
            By::Task(id) => actor(id, &turns, sessions, (reviewers, deciders), live),
        });
    }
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
        // A wait refuses a cycle when recorded; one that exists anyway is main's to break.
        if !seen.insert(id) {
            return live.clone();
        }
        return match turns.get(id) {
            // A pending question holds the prerequisite in any phase: its respondent moves it.
            Some((.., true)) => deciders.get(id).cloned().or_else(|| live.clone()),
            // Only a reviewer who may assess now moves a report; without one, main finds one.
            Some((Phase::Reported, ..)) => reviewers.get(id).cloned().or_else(|| live.clone()),
            Some((Phase::Ready, ..)) | Some((Phase::Waiting, Some(By::Member), _)) => None,
            Some((Phase::Waiting, Some(By::Task(next)), _)) => {
                id = next;
                continue;
            }
            // A waiting prerequisite that needs main's decision, or has no step, is main's; its
            // stopped worker cannot move it.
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
        // A waits on B, B waits on C, C is reported to R: R acts, not B's stopped worker.
        let chain = [
            ("a", Phase::Waiting, task("b")),
            ("b", Phase::Waiting, task("c")),
            ("c", Phase::Reported, None),
        ];
        assert_eq!(who(&chain, "b", &authorized), Some("reviewer-r".into()));
        // Without a reviewer who may assess C now, main finds one; the nominal judge does not act.
        assert_eq!(who(&chain, "b", &HashMap::new()), live);
        // Deeper chains end at a running worker, a ready pickup, or main's decision.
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
        // A waiting prerequisite with no step is main's, not its stopped worker's.
        assert_eq!(at((Phase::Waiting, None)), live);
        // A pending question on a prerequisite, in any phase, is its respondent's to move.
        let mut held = turns(&deeper((Phase::Waiting, None)));
        held.get_mut("d").unwrap().2 = true;
        let deciders: HashMap<String, String> = [("d".into(), "commander".into())].into();
        let asked = |t: &Turns| actor("b", t, &sessions, (&authorized, &deciders), &live);
        assert_eq!(asked(&held), Some("commander".into()));
        held.get_mut("d").unwrap().0 = Phase::Reported;
        assert_eq!(asked(&held), Some("commander".into()));
        // A cycle that slipped past recording is main's to break and does not loop.
        let cycle = [
            ("b", Phase::Waiting, task("c")),
            ("c", Phase::Waiting, task("b")),
        ];
        assert_eq!(who(&cycle, "b", &authorized), live);
    }
}
