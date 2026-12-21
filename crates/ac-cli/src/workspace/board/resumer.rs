use super::Goal;
use crate::journal::{generated::Phase, prerequisites::By};
use std::collections::HashMap;

pub(super) fn resolve(
    goals: &mut [Goal],
    sessions: &HashMap<&str, Option<String>>,
    reviewers: &HashMap<String, String>,
    live: &Option<String>,
) {
    let turns: HashMap<String, (Phase, String, Option<By>)> = goals
        .iter()
        .flat_map(|g| &g.work)
        .map(|w| {
            (
                w.task.clone(),
                (w.phase, w.judge.clone(), w.resumes_by.clone()),
            )
        })
        .collect();
    let actor = |id: &str| match turns.get(id) {
        Some((Phase::Reported, judge, _)) => {
            Some(reviewers.get(id).cloned().unwrap_or_else(|| judge.clone()))
        }
        Some((Phase::Ready, ..)) | Some((Phase::Waiting, _, Some(By::Member))) => None,
        Some((Phase::Waiting, _, Some(By::Main))) => live.clone(),
        _ => sessions.get(id).cloned().flatten(),
    };
    for work in goals.iter_mut().flat_map(|g| g.work.iter_mut()) {
        work.resumer = work.resumes_by.as_ref().map(|by| match by {
            By::Member => None,
            By::Main => live.clone(),
            By::Task(id) => actor(id),
        });
    }
}
