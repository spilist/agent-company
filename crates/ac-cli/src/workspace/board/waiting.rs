use super::{
    Decision, Goal, ThreadView,
    generated::{WaitRole, wait_role},
};
use crate::{journal::generated::Phase, workspace::types::Target};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

/// The first screen's next actors. Conversations covered by Decisions or a
/// task wait get no second row. A judge can differ from the assigned worker.
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Wait {
    Needs {
        thread: String,
        session: Option<String>,
    },
    Work {
        mission: String,
        task: String,
        thread: Option<String>,
        session: Option<String>,
        title: String,
        phase: Phase,
        standing: String,
    },
}

pub fn waiting(
    goals: &[Goal],
    threads: &[ThreadView],
    decisions: &[Decision],
    viewer: Option<&str>,
    inbox: bool,
) -> Vec<Wait> {
    let mut covered: HashSet<_> = decisions.iter().map(|d| d.thread.as_str()).collect();
    let by_task: HashMap<_, _> = threads
        .iter()
        .filter_map(|t| match &t.thread.target {
            // Only the original task conversation owns routing.
            Target::Task { id } if *id == t.thread.id => Some((id, &t.thread)),
            _ => None,
        })
        .collect();
    let mut work = Vec::new();
    for goal in goals {
        for task in &goal.work {
            let thread = by_task.get(&task.task);
            if inbox && thread.is_none() {
                continue;
            }
            let decided = covered.contains(task.task.as_str());
            let session = match wait_role(goal.closed, decided, task.phase) {
                WaitRole::Judge => Some(task.judge.clone()),
                WaitRole::Session => thread.and_then(|t| t.session.clone()),
                WaitRole::OmitRow => continue,
            };
            covered.insert(&task.task);
            work.push(Wait::Work {
                mission: goal.mission.clone(),
                task: task.task.clone(),
                thread: thread.map(|t| t.id.clone()),
                session,
                title: task.title.clone(),
                phase: task.phase,
                standing: task.standing.clone(),
            });
        }
    }
    threads
        .iter()
        .filter(|t| {
            t.status.needs_me
                && !covered.contains(t.thread.id.as_str())
                && !matches!(&t.thread.target, Target::Task {id} if covered.contains(id.as_str()))
        })
        .map(|t| Wait::Needs {
            thread: t.thread.id.clone(),
            session: viewer.map(str::to_owned),
        })
        .chain(work)
        .collect()
}
