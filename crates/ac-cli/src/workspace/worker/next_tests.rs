use super::*;
use crate::journal::generated::State;
use crate::journal::types::{Expected, Report, TaskRevision};
use crate::workspace::board::{GoalCondition, GoalWork};
use crate::workspace::perf;
use crate::workspace::types::Thread;

/// The snapshot's reviewer map for these fixtures: the commander judges what it consumes.
fn reviewers(journal: &Journal) -> std::collections::HashMap<String, String> {
    journal
        .tasks
        .iter()
        .filter(|task| task.requirements().consumer == "commander")
        .map(|task| (task.id.clone(), "commander".to_owned()))
        .collect()
}

fn task(id: &str, phase: Phase, consumer: &str, requirements: &str) -> Task {
    Task {
        id: id.into(),
        mission: "m1".into(),
        state: State {
            phase,
            revision: 1,
            generation: 1,
        },
        current_sortie: (phase == Phase::Running).then(|| format!("s-{id}")),
        latest_report: None,
        reference: None,
        repository: Some("ac".into()),
        revisions: vec![TaskRevision {
            revision: 1,
            mission_revision: 1,
            title: format!("title {id}"),
            requirements: requirements.into(),
            consumer: consumer.into(),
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

fn work(task: &str, phase: Phase) -> GoalWork {
    GoalWork {
        task: task.into(),
        repository: "ac".into(),
        title: format!("title {task}"),
        judge: "commander".into(),
        phase,
        label: String::new(),
        standing: String::new(),
        queued: false,
        held: false,
        undecided: false,
        conditions: vec![GoalCondition {
            text: format!("condition {task}"),
            square: crate::workspace::board::generated::Square::Unmet,
        }],
        accepted: None,
        since: None,
        why: None,
        start: None,
    }
}

fn goal(mission: &str, closed: bool, work: Vec<GoalWork>, met: u64, dropped: u64) -> Goal {
    Goal {
        area: None,
        mission: mission.into(),
        repository: "ac".into(),
        title: format!("goal {mission}"),
        closed,
        met,
        dropped,
        untouched: false,
        work,
        pulse: Default::default(),
    }
}

fn journal(tasks: Vec<Task>) -> Journal {
    Journal {
        schema: "ac.journal.v1",
        store: "store".into(),
        observed_at: "2026-12-20T00:00:00Z".into(),
        missions: vec![],
        tasks,
        entries: vec![],
    }
}

fn thread(task: &str, session: Option<&str>) -> Thread<()> {
    Thread {
        id: task.into(),
        target: Target::Task { id: task.into() },
        revision: 1,
        generation: 1,
        session: session.map(str::to_owned),
        route_role: None,
        hold_seconds: 0,
        context: (),
    }
}

fn empty_db() -> Connection {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch("CREATE TABLE workspace_requests(key TEXT, request TEXT);")
        .unwrap();
    db
}

fn ok_perf() -> perf::Perf {
    let dir = tempfile::tempdir().unwrap();
    perf::projection(dir.path()).0
}

fn regression_perf(stale: bool) -> perf::Perf {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("evidence")).unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let at = if stale {
        now - 10 * 24 * 3600
    } else {
        now - 10
    };
    let older = at - 10;
    let rows = format!(
        "{{\"rev\":\"a\",\"at\":{older},\"ms\":100.0}}\n{{\"rev\":\"b\",\"at\":{at},\"ms\":1000.0}}\n"
    );
    std::fs::write(dir.path().join("evidence/perf-series.jsonl"), rows).unwrap();
    perf::projection(dir.path()).0
}

#[test]
fn hold_or_queue_is_skipped_for_a_later_actionable_condition() {
    let j = journal(vec![
        task("t1", Phase::Reported, "commander", "1. first"),
        task("t2", Phase::Reported, "commander", "1. second"),
        task("t3", Phase::Reported, "commander", "1. third"),
    ]);
    let mut held = work("t1", Phase::Reported);
    held.held = true;
    held.standing = "Held by a question".into();
    let mut queued = work("t2", Phase::Reported);
    queued.queued = true;
    queued.standing = "Check publication".into();
    let goals = vec![goal(
        "m1",
        false,
        vec![held, queued, work("t3", Phase::Reported)],
        0,
        0,
    )];
    let db = empty_db();
    let next = project::<()>(
        &db,
        &j,
        &goals,
        &[thread("t1", None), thread("t2", None), thread("t3", None)],
        &[],
        &ok_perf(),
        &reviewers(&j),
        None,
    )
    .unwrap()
    .unwrap();
    assert_eq!(next.action, "assess");
    assert_eq!(next.task.as_deref(), Some("t3"));
    assert_eq!(next.condition.as_deref(), Some("condition t3"));
}

#[test]
fn all_blocked_returns_the_first_blocked_reason_and_scopes_goals() {
    let j = journal(vec![
        task("t1", Phase::Reported, "commander", "1. first"),
        task("t2", Phase::Reported, "commander", "1. second"),
    ]);
    let mut held = work("t1", Phase::Reported);
    held.held = true;
    held.standing = "Held".into();
    let mut queued = work("t2", Phase::Reported);
    queued.queued = true;
    queued.standing = "Queued".into();
    let goals = vec![goal("m1", false, vec![held, queued], 0, 0)];
    let db = empty_db();
    let next = project::<()>(
        &db,
        &j,
        &goals,
        &[thread("t1", None), thread("t2", None)],
        &[],
        &ok_perf(),
        &reviewers(&j),
        None,
    )
    .unwrap()
    .unwrap();
    assert_eq!(next.action, "stop");
    assert!(next.reason.starts_with("hold:t1:"), "{}", next.reason);

    let mut undecided = work("t2", Phase::Reported);
    undecided.undecided = true;
    let j2 = journal(vec![
        task("t1", Phase::Reported, "commander", "1. first"),
        task("t2", Phase::Reported, "commander", "1. second"),
    ]);
    let goals2 = vec![
        goal("m1", false, vec![undecided], 0, 0),
        goal("m2", false, vec![work("t1", Phase::Reported)], 0, 0),
    ];
    let next = project::<()>(
        &db,
        &j2,
        &goals2,
        &[thread("t1", None), thread("t2", None)],
        &[],
        &ok_perf(),
        &reviewers(&j),
        None,
    )
    .unwrap()
    .unwrap();
    assert_eq!(next.action, "assess");
    assert_eq!(next.task.as_deref(), Some("t1"));
}

#[test]
fn ready_and_task_level_condition_label_route_to_take() {
    let j = journal(vec![task(
        "t1",
        Phase::Ready,
        "commander",
        "1. one\n2. two",
    )]);
    let mut w = work("t1", Phase::Ready);
    w.conditions = vec![
        GoalCondition {
            text: "one".into(),
            square: crate::workspace::board::generated::Square::Unmet,
        },
        GoalCondition {
            text: "two".into(),
            square: crate::workspace::board::generated::Square::Unmet,
        },
    ];
    let goals = vec![goal("m1", false, vec![w], 0, 0)];
    let next = project::<()>(
        &empty_db(),
        &j,
        &goals,
        &[thread("t1", None)],
        &[],
        &ok_perf(),
        &reviewers(&j),
        None,
    )
    .unwrap()
    .unwrap();
    assert_eq!(next.action, "take");
    assert_eq!(next.condition.as_deref(), Some("one"));
    assert_eq!(next.phase, Some(Phase::Ready));
}

#[test]
fn waiting_and_running_route_to_their_owner() {
    let j = journal(vec![
        task("w1", Phase::Waiting, "commander", "1. wait"),
        task("r1", Phase::Running, "commander", "1. run"),
    ]);
    let mut waiting = work("w1", Phase::Waiting);
    waiting.why = Some("upstream answers".into());
    let goals = vec![goal("m1", false, vec![waiting], 0, 0)];
    let next = project::<()>(
        &empty_db(),
        &j,
        &goals,
        &[thread("w1", Some("worker-a"))],
        &[],
        &ok_perf(),
        &reviewers(&j),
        None,
    )
    .unwrap()
    .unwrap();
    assert_eq!(next.action, "resume");
    assert_eq!(next.actor.as_deref(), Some("worker-a"));
    assert_eq!(next.why.as_deref(), Some("upstream answers"));

    let goals = vec![goal("m1", false, vec![work("r1", Phase::Running)], 0, 0)];
    let next = project::<()>(
        &empty_db(),
        &j,
        &goals,
        &[thread("r1", Some("worker-b"))],
        &[],
        &ok_perf(),
        &reviewers(&j),
        None,
    )
    .unwrap()
    .unwrap();
    assert_eq!(next.action, "work");
    assert_eq!(next.actor.as_deref(), Some("worker-b"));
}

#[test]
fn assess_requires_the_reported_consumer_and_its_authority() {
    let mut t = task("t1", Phase::Reported, "missing-reviewer", "1. report");
    t.latest_report = Some("r1".into());
    t.reports.push(Report {
        id: "r1".into(),
        sortie: "s1".into(),
        basis: Expected {
            mission_revision: 1,
            revision: 1,
            generation: 1,
        },
        actor: "worker-a".into(),
        outcome: crate::journal::types::Outcome::Delivered,
        summary: "done".into(),
        resume_when: None,
        evidence: vec![],
        commit: None,
        gate: None,
        recorded_at: "2026-12-20T00:00:00Z".into(),
    });
    let j = journal(vec![t]);
    let goals = vec![goal("m1", false, vec![work("t1", Phase::Reported)], 0, 0)];
    let next = project::<()>(
        &empty_db(),
        &j,
        &goals,
        &[thread("t1", None)],
        &[],
        &ok_perf(),
        &reviewers(&j),
        None,
    )
    .unwrap()
    .unwrap();
    assert_eq!(next.action, "stop");
    assert!(
        next.reason.starts_with("assess_unavailable:"),
        "{}",
        next.reason
    );
}

#[test]
fn cost_limit_blocks_running_task_and_its_goal_does_not_hide_later_goal() {
    let j = journal(vec![
        task("r1", Phase::Running, "commander", "1. run"),
        task("t2", Phase::Reported, "commander", "1. report"),
    ]);
    let db = empty_db();
    db.execute(
        "INSERT INTO workspace_requests VALUES('limit',?1)",
        [serde_json::json!({"command":{"operation":"wait","task":"r1","sortie":"s-r1","worker_limit":{"kind":"go_limit"}}}).to_string()],
    )
    .unwrap();
    let goals = vec![goal("m1", false, vec![work("r1", Phase::Running)], 0, 0)];
    let next = project::<()>(
        &db,
        &j,
        &goals,
        &[thread("r1", Some("worker-a"))],
        &[],
        &ok_perf(),
        &reviewers(&j),
        None,
    )
    .unwrap()
    .unwrap();
    assert_eq!(next.action, "stop");
    assert_eq!(next.reason, "cost_limit:r1");

    let goals = vec![
        goal("m1", false, vec![work("r1", Phase::Running)], 0, 0),
        goal("m2", false, vec![work("t2", Phase::Reported)], 0, 0),
    ];
    let next = project::<()>(
        &db,
        &j,
        &goals,
        &[thread("r1", Some("worker-a")), thread("t2", None)],
        &[],
        &ok_perf(),
        &reviewers(&j),
        None,
    )
    .unwrap()
    .unwrap();
    assert_eq!(next.action, "assess");
    assert_eq!(next.task.as_deref(), Some("t2"));
}

#[test]
fn closed_goals_and_open_empty_goal_have_distinct_stop_reasons() {
    let db = empty_db();
    let j = journal(vec![]);
    let accepted = goal("m1", true, vec![work("a1", Phase::Accepted)], 1, 0);
    let next = project::<()>(
        &db,
        &j,
        &[accepted],
        &[],
        &[],
        &ok_perf(),
        &reviewers(&j),
        None,
    )
    .unwrap()
    .unwrap();
    assert_eq!(next.action, "stop");
    assert!(next.reason.starts_with("achieved:"), "{}", next.reason);

    let stopped = goal("m1", true, vec![work("a1", Phase::Cancelled)], 0, 1);
    let next = project::<()>(
        &db,
        &j,
        &[stopped],
        &[],
        &[],
        &ok_perf(),
        &reviewers(&j),
        None,
    )
    .unwrap()
    .unwrap();
    assert!(next.reason.starts_with("stopped:"), "{}", next.reason);

    let mixed = goal(
        "m1",
        true,
        vec![work("a1", Phase::Accepted), work("a2", Phase::Cancelled)],
        1,
        1,
    );
    let next = project::<()>(
        &db,
        &j,
        &[mixed],
        &[],
        &[],
        &ok_perf(),
        &reviewers(&j),
        None,
    )
    .unwrap()
    .unwrap();
    assert!(next.reason.starts_with("closed:"), "{}", next.reason);

    let empty = goal("m2", false, vec![], 0, 0);
    let next = project::<()>(
        &db,
        &j,
        &[empty],
        &[],
        &[],
        &ok_perf(),
        &reviewers(&j),
        None,
    )
    .unwrap()
    .unwrap();
    assert_eq!(next.reason, "open_without_work:m2");
}

#[test]
fn a_fresh_degradation_is_next_once_nothing_is_left_to_take_even_beside_closed_goals() {
    let db = empty_db();
    let j = journal(vec![]);
    assert!(
        project::<()>(&db, &j, &[], &[], &[], &ok_perf(), &reviewers(&j), None)
            .unwrap()
            .is_none()
    );
    let next = project::<()>(
        &db,
        &j,
        &[],
        &[],
        &[],
        &regression_perf(false),
        &reviewers(&j),
        None,
    )
    .unwrap()
    .unwrap();
    assert_eq!(next.action, "degradation");
    assert_eq!(next.actor.as_deref(), Some("main"));
    assert!(next.reason.contains("regression"), "{}", next.reason);
    assert!(
        project::<()>(
            &db,
            &j,
            &[],
            &[],
            &[],
            &regression_perf(true),
            &reviewers(&j),
            None
        )
        .unwrap()
        .is_none()
    );
    let achieved = goal("m1", true, vec![work("a1", Phase::Accepted)], 1, 0);
    let fresh = project::<()>(
        &db,
        &j,
        std::slice::from_ref(&achieved),
        &[],
        &[],
        &regression_perf(false),
        &reviewers(&j),
        None,
    )
    .unwrap()
    .unwrap();
    assert_eq!(fresh.action, "degradation", "{fresh:?}");
    let stale = project::<()>(
        &db,
        &j,
        &[achieved],
        &[],
        &[],
        &regression_perf(true),
        &reviewers(&j),
        None,
    )
    .unwrap()
    .unwrap();
    assert!(stale.reason.starts_with("achieved:"), "{}", stale.reason);
}

#[test]
fn selection_is_deterministic_by_mission_and_task_id() {
    let j = journal(vec![
        task("t2", Phase::Reported, "commander", "1. two"),
        task("t1", Phase::Reported, "commander", "1. one"),
    ]);
    let goals = vec![
        goal("m2", false, vec![work("t2", Phase::Reported)], 0, 0),
        goal("m1", false, vec![work("t1", Phase::Reported)], 0, 0),
    ];
    let db = empty_db();
    let next = project::<()>(
        &db,
        &j,
        &goals,
        &[thread("t1", None), thread("t2", None)],
        &[],
        &ok_perf(),
        &reviewers(&j),
        None,
    )
    .unwrap()
    .unwrap();
    assert_eq!(next.mission.as_deref(), Some("m1"));
    assert_eq!(next.task.as_deref(), Some("t1"));
}
