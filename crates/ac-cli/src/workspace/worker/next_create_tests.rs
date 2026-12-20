use super::*;
use crate::conversations::Event;
use crate::journal::Journal;
use crate::journal::Source;
use crate::journal::generated::{Phase, State};
use crate::journal::types::{Mission, MissionRevision, Task, TaskRevision};
use crate::workspace::board::{Goal, GoalCondition, GoalWork};
use crate::workspace::lifecycle;
use crate::workspace::perf;
use crate::workspace::worker::next::project;

fn event() -> Event {
    Event {
        id: "e".into(),
        timestamp: "2026-12-20T00:00:00Z".into(),
        kind: "message".into(),
        role: "user".into(),
        origin: "human".into(),
        content: vec![],
        record: serde_json::json!({}),
    }
}

fn mission(intent: &str) -> Mission {
    Mission {
        id: "m1".into(),
        repository: Some("ac".into()),
        revisions: vec![MissionRevision {
            revision: 1,
            title: "Goal".into(),
            intent: intent.into(),
            source: Source {
                session: "s".into(),
                event: "e".into(),
                snapshot: "d".into(),
            },
            original: event(),
            before: vec![],
            after: vec![],
            actor: "main".into(),
            recorded_at: "2026-12-20T00:00:00Z".into(),
            amended: None,
        }],
    }
}

fn task(requirements: &str) -> Task {
    Task {
        id: "t1".into(),
        mission: "m1".into(),
        state: State {
            phase: Phase::Accepted,
            revision: 1,
            generation: 1,
        },
        current_sortie: None,
        latest_report: None,
        reference: None,
        repository: Some("ac".into()),
        revisions: vec![TaskRevision {
            revision: 1,
            mission_revision: 1,
            title: "Old condition".into(),
            requirements: requirements.into(),
            consumer: "commander".into(),
            authority: "a".into(),
            reason: "r".into(),
            actor: "main".into(),
            recorded_at: "2026-12-20T00:00:00Z".into(),
        }],
        sorties: vec![],
        reports: vec![],
        assessments: vec![],
    }
}

fn closed_goal() -> Goal {
    Goal {
        area: None,
        mission: "m1".into(),
        repository: "ac".into(),
        title: "Goal".into(),
        closed: true,
        met: 1,
        dropped: 0,
        untouched: false,
        work: vec![GoalWork {
            task: "t1".into(),
            repository: "ac".into(),
            title: "Old condition".into(),
            judge: "commander".into(),
            phase: Phase::Accepted,
            label: String::new(),
            standing: String::new(),
            queued: false,
            held: false,
            undecided: false,
            conditions: vec![GoalCondition {
                text: "old condition".into(),
                square: crate::workspace::board::generated::Square::Met,
            }],
            accepted: None,
            since: None,
            why: None,
            start: None,
        }],
        pulse: Default::default(),
    }
}

#[test]
fn exhausted_closed_goal_with_uncovered_latest_revision_condition_creates() {
    let db = Connection::open_in_memory().unwrap();
    let journal = Journal {
        schema: "ac.journal.v1",
        store: "store".into(),
        observed_at: "2026-12-20T00:00:00Z".into(),
        missions: vec![mission(
            "1. old condition\n2. Counterexample: remaining condition.\nRuled out by creating it.",
        )],
        tasks: vec![task("1. old condition")],
        entries: vec![],
    };
    let dir = tempfile::tempdir().unwrap();
    let perf = perf::projection(dir.path()).0;
    let next = project::<()>(
        &db,
        &journal,
        &[closed_goal()],
        &[],
        &[],
        &perf,
        &lifecycle::Mains::default(),
    )
    .unwrap()
    .unwrap();
    assert_eq!(next.action, "create");
    assert_eq!(
        next.condition.as_deref(),
        Some("Counterexample: remaining condition. Ruled out by creating it."),
    );
    assert_eq!(next.revision, Some(1));
    let journal = Journal {
        missions: vec![mission("1. old condition")],
        tasks: vec![task("1. old condition")],
        ..journal
    };
    let next = project::<()>(
        &db,
        &journal,
        &[closed_goal()],
        &[],
        &[],
        &perf,
        &lifecycle::Mains::default(),
    )
    .unwrap()
    .unwrap();
    assert_eq!(next.action, "stop");
    assert!(next.reason.starts_with("achieved:"), "{}", next.reason);
}
