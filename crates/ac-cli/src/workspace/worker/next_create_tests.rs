use super::*;
use crate::conversations::Event;
use crate::journal::Source;
use crate::workspace::worker::selection::tests as fixture;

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
    fixture::task("t1", requirements, "2026-12-20T00:00:00Z")
}

fn finished_goal() -> Goal {
    Goal {
        awaiting_outcome: true,
        ..fixture::goal(&["t1"])
    }
}

fn journal(missions: Vec<Mission>, tasks: Vec<Task>) -> Journal {
    Journal {
        missions,
        ..fixture::journal(tasks)
    }
}

fn revised(first: &str, latest: &str) -> Mission {
    let mut mission = mission(first);
    mission.revisions.push(revision(2, latest));
    mission
}

fn first(journal: &Journal, goal: &Goal) -> Option<(u64, String)> {
    super::uncovered_conditions::<()>(journal, std::slice::from_ref(goal), &[], &[])
        .into_iter()
        .next()
        .map(|(_, revision, condition)| (revision.revision, condition))
}

const TWO: &str =
    "1. old condition\n2. Counterexample: remaining condition.\nRuled out by creating it.";
const REMAINING: &str = "Counterexample: remaining condition. Ruled out by creating it.";

#[test]
fn paraphrasing_one_result_cannot_hide_another() {
    let mut j = journal(
        vec![mission("1. Export CSV\n2. Reject invalid dates")],
        vec![task("1. Download comma-separated records")],
    );
    assert_eq!(first(&j, &finished_goal()), Some((1, "Export CSV".into())));
    j.tasks.push(task("1. Export CSV"));
    assert_eq!(
        first(&j, &finished_goal()),
        Some((1, "Reject invalid dates".into()))
    );
}

#[test]
fn titles_substrings_and_superseded_requirements_are_not_coverage() {
    let mut t = task("1. Export");
    let mut latest = t.revisions[0].clone();
    latest.revision = 2;
    latest.title = "Export".into();
    latest.requirements = "1. Export CSV".into();
    t.revisions.push(latest);
    let j = journal(vec![mission("1. Export CSV\n2. Export")], vec![t]);
    assert_eq!(first(&j, &finished_goal()), Some((1, "Export".into())));
}

#[test]
fn adopting_a_revision_cannot_hide_its_new_condition() {
    let mut adopted = task("1. old   condition");
    let mut adoption = adopted.revisions[0].clone();
    adoption.revision = 2;
    adoption.mission_revision = 2;
    adopted.revisions.push(adoption);
    let j = journal(vec![revised("1. old condition", TWO)], vec![adopted]);
    assert_eq!(first(&j, &finished_goal()), Some((2, REMAINING.into())));
}

#[test]
fn open_undecided_or_amended_goals_stay_with_main() {
    let j = journal(vec![mission(TWO)], vec![task("1. old condition")]);
    let mut open = finished_goal();
    open.awaiting_outcome = false;
    assert_eq!(first(&j, &open), None, "work still open: main plans");
    let mut undecided = finished_goal();
    undecided.work[0].undecided = true;
    assert_eq!(first(&j, &undecided), None, "a decision is pending");
    let mut amended = mission(TWO);
    amended.revisions[0].amended = Some(serde_json::json!({"body": "withdrawn"}));
    let j = journal(vec![amended], vec![task("1. old condition")]);
    assert_eq!(
        first(&j, &finished_goal()),
        None,
        "the cited message changed"
    );
}

#[test]
fn a_recorded_judgement_ends_planning_but_a_legacy_closure_does_not() {
    let j = journal(vec![mission(TWO)], vec![task("1. old condition")]);
    for (outcome, planned) in [
        (GoalOutcome::Achieved, false),
        (GoalOutcome::Stopped, false),
        (GoalOutcome::Legacy, true),
    ] {
        let mut goal = finished_goal();
        goal.closed = true;
        goal.awaiting_outcome = false;
        goal.outcome = Some(outcome);
        assert_eq!(first(&j, &goal).is_some(), planned, "{outcome:?}");
    }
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
    assert!(
        command["title"]
            .as_str()
            .unwrap()
            .starts_with("Verify prior results")
    );
    assert_eq!(command["title"].as_str().unwrap().chars().count(), 120);
    assert_eq!(command["requirements"], format!("1. {condition}"));
}
