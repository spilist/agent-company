use super::Goal;
use crate::journal::{generated::Phase, prerequisites::By};
use std::collections::{HashMap, HashSet};

type Turns = HashMap<String, (Phase, String, Option<By>)>;

/// Names who can move each waiting row: nobody in particular for member pickup, the live main for a
/// decision, and for an open prerequisite whoever can move that prerequisite. A waiting
/// prerequisite is followed down its own chain, so A → B → C with C reported names C's reviewer,
/// never B's stopped worker. Every journal task has a goal row when the pulse runs, so the chain
/// never leaves `goals`; an unknown task falls back to its conversation's session.
pub(super) fn resolve(
    goals: &mut [Goal],
    sessions: &HashMap<&str, Option<String>>,
    reviewers: &HashMap<String, String>,
    live: &Option<String>,
) {
    let turns: Turns = goals
        .iter()
        .flat_map(|g| &g.work)
        .map(|w| {
            (
                w.task.clone(),
                (w.phase, w.judge.clone(), w.resumes_by.clone()),
            )
        })
        .collect();
    for work in goals.iter_mut().flat_map(|g| g.work.iter_mut()) {
        work.resumer = work.resumes_by.as_ref().map(|by| match by {
            By::Member => None,
            By::Main => live.clone(),
            By::Task(id) => actor(id, &turns, sessions, reviewers, live),
        });
    }
}

fn actor<'a>(
    mut id: &'a str,
    turns: &'a Turns,
    sessions: &HashMap<&str, Option<String>>,
    reviewers: &HashMap<String, String>,
    live: &Option<String>,
) -> Option<String> {
    let mut seen = HashSet::new();
    loop {
        // A wait refuses a cycle when recorded; one that exists anyway is main's to break.
        if !seen.insert(id) {
            return live.clone();
        }
        return match turns.get(id) {
            Some((Phase::Reported, judge, _)) => {
                Some(reviewers.get(id).cloned().unwrap_or_else(|| judge.clone()))
            }
            Some((Phase::Ready, ..)) | Some((Phase::Waiting, _, Some(By::Member))) => None,
            Some((Phase::Waiting, _, Some(By::Task(next)))) => {
                id = next;
                continue;
            }
            // A waiting prerequisite that needs a decision, or whose step is undecided, is main's;
            // its stopped worker cannot move it.
            Some((Phase::Waiting, _, Some(By::Main) | None)) => live.clone(),
            _ => sessions.get(id).cloned().flatten(),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turns(rows: &[(&str, Phase, &str, Option<By>)]) -> Turns {
        rows.iter()
            .map(|(id, phase, judge, by)| ((*id).into(), (*phase, (*judge).into(), by.clone())))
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
        let reviewers: HashMap<String, String> = [("c".into(), "reviewer-r".into())].into();
        let live = Some("main".to_owned());
        let who = |rows: &[(&str, Phase, &str, Option<By>)], id: &str| {
            actor(id, &turns(rows), &sessions, &reviewers, &live)
        };
        // A waits on B, B waits on C, C is reported to R: R acts, not B's stopped worker.
        let chain = [
            ("a", Phase::Waiting, "j", task("b")),
            ("b", Phase::Waiting, "j", task("c")),
            ("c", Phase::Reported, "j", None),
        ];
        assert_eq!(who(&chain, "b"), Some("reviewer-r".into()));
        // Deeper chains end at a running worker, a ready pickup, or main's decision.
        let deeper = |end: (Phase, Option<By>)| {
            [
                ("b", Phase::Waiting, "j", task("c")),
                ("c", Phase::Waiting, "j", task("d")),
                ("d", end.0, "j", end.1),
            ]
        };
        assert_eq!(
            who(&deeper((Phase::Running, None)), "b"),
            Some("worker-d".into())
        );
        assert_eq!(who(&deeper((Phase::Ready, None)), "b"), None);
        assert_eq!(who(&deeper((Phase::Waiting, Some(By::Member))), "b"), None);
        assert_eq!(who(&deeper((Phase::Waiting, Some(By::Main))), "b"), live);
        // An undecided waiting prerequisite has no step; main, not its stopped worker, acts.
        assert_eq!(who(&deeper((Phase::Waiting, None)), "b"), live);
        // A cycle that slipped past recording is main's to break and does not loop.
        let cycle = [
            ("b", Phase::Waiting, "j", task("c")),
            ("c", Phase::Waiting, "j", task("b")),
        ];
        assert_eq!(who(&cycle, "b"), live);
    }
}
