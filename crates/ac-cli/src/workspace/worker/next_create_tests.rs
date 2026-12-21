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
use rusqlite::Connection;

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

fn revision(revision: u64, intent: &str) -> MissionRevision {
    MissionRevision {
        revision,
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
    }
}

fn mission(intent: &str) -> Mission {
    Mission {
        id: "m1".into(),
        repository: Some("ac".into()),
        revisions: vec![revision(1, intent)],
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

fn revised(first: &str, latest: &str) -> Mission {
    let mut mission = mission(first);
    mission.revisions.push(revision(2, latest));
    mission
}

fn next_of(journal: &Journal) -> crate::workspace::worker::next::NextWork {
    let db = Connection::open_in_memory().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let perf = perf::projection(dir.path()).0;
    project::<()>(
        &db,
        journal,
        &[closed_goal()],
        &[],
        &[],
        &perf,
        &lifecycle::Mains::default(),
    )
    .unwrap()
    .unwrap()
}

fn journal(missions: Vec<Mission>) -> Journal {
    Journal {
        schema: "ac.journal.v1",
        store: "store".into(),
        observed_at: "2026-12-20T00:00:00Z".into(),
        missions,
        tasks: vec![task("1. Old condition worded by main")],
        entries: vec![],
    }
}

#[test]
fn a_condition_a_revision_adds_after_the_work_is_exhausted_is_created() {
    let next = next_of(&journal(vec![revised(
        "1. old condition",
        "1. old condition\n2. Counterexample: remaining condition.\nRuled out by creating it.",
    )]));
    assert_eq!(next.action, "create");
    assert_eq!(
        next.condition.as_deref(),
        Some("Counterexample: remaining condition. Ruled out by creating it."),
    );
    assert_eq!(next.revision, Some(2));
}

#[test]
fn a_condition_the_planner_already_saw_is_not_reopened_however_it_was_worded() {
    // Main wrote the task in its own words against revision 1, which held both conditions: the
    // live board had four such closed goals that a text match alone would have reopened.
    let next = next_of(&journal(vec![mission(
        "1. old condition\n2. Counterexample: remaining condition.\nRuled out by creating it.",
    )]));
    assert_eq!(next.action, "stop");
    assert!(next.reason.starts_with("achieved:"), "{}", next.reason);
}

#[test]
fn the_work_request_carries_the_projected_goal_thread_basis_and_fixed_key() {
    assert_eq!(request(&json!({"uncovered": null})), None);
    let condition = "x".repeat(130);
    let board = json!({"uncovered": {
        "mission": "m1", "revision": 2, "condition": condition, "thread": "th",
        "basis": {"context_revision": 3}, "consumer": "main-a", "key": "next-k"
    }});
    let request = request(&board).unwrap();
    assert_eq!(request["key"], "next-k");
    let command = &request["command"];
    assert_eq!(command["operation"], "work");
    assert_eq!(command["thread"], "th");
    assert_eq!(command["basis"], json!({"context_revision": 3}));
    assert_eq!(command["mission_revision"], 2);
    assert_eq!(command["consumer"], "main-a");
    assert_eq!(command["session"], Value::Null);
    assert_eq!(command["repository"], Value::Null);
    assert_eq!(command["title"].as_str().unwrap().chars().count(), 120);
    assert_eq!(command["requirements"], format!("1. {condition}"));
}
