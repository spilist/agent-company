use super::*;
use crate::journal::GateStatus;
use crate::journal::generated::State;
use crate::journal::types::{Expected, Report, TaskRevision};
use crate::workspace::board::{GoalCondition, StartHold};

fn task(id: &str, title: &str, requirements: &str, at: &str) -> Task {
    Task {
        id: id.into(),
        mission: "m1".into(),
        state: State {
            phase: Phase::Ready,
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
            title: title.into(),
            requirements: requirements.into(),
            consumer: "main".into(),
            authority: "a".into(),
            reason: "r".into(),
            actor: "main".into(),
            recorded_at: at.into(),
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
        title: task.into(),
        judge: "main".into(),
        phase,
        label: "".into(),
        standing: "".into(),
        queued: false,
        held: false,
        undecided: false,
        conditions: vec![GoalCondition {
            text: "one condition".into(),
            square: crate::workspace::board::generated::Square::Unmet,
        }],
        accepted: None,
        since: None,
        why: None,
        start: None,
    }
}

fn goal(mission: &str, work: Vec<GoalWork>) -> Goal {
    Goal {
        area: None,
        mission: mission.into(),
        repository: "ac".into(),
        title: "goal".into(),
        closed: false,
        met: 0,
        dropped: 0,
        untouched: false,
        work,
        pulse: Default::default(),
    }
}

fn thread(task: &str, session: Option<&str>, hold: u64) -> Thread<()> {
    Thread {
        id: format!("th-{task}"),
        target: Target::Task { id: task.into() },
        revision: 1,
        generation: 1,
        session: session.map(str::to_owned),
        route_role: None,
        hold_seconds: hold,
        context: (),
    }
}

fn journal(tasks: Vec<Task>) -> Journal {
    Journal {
        schema: "ac.journal.v1",
        store: "store".into(),
        observed_at: "2026-12-19T00:00:00Z".into(),
        missions: vec![],
        tasks,
        entries: vec![],
    }
}

fn ids(rows: &[Value]) -> Vec<String> {
    rows.iter()
        .filter(|r| r["candidate"] == true)
        .filter_map(|r| r["task"].as_str().map(str::to_owned))
        .collect()
}

#[test]
fn blocked_goal_precedes_plain_work_and_prose_never_decides() {
    let screen = task(
        "z-screen",
        "Screen board ui",
        "web svelte page",
        "2026-06-01T00:00:00Z",
    );
    let portable = task(
        "a-port",
        "격리를 리눅스에 묶지 않고",
        "리눅스 의존을 없애 macOS 대원도 보고한다",
        "2026-06-01T00:00:00Z",
    );
    let repair = task(
        "m-queue",
        "Queue repair",
        "no screen change",
        "2026-07-01T00:00:00Z",
    );
    let j = journal(vec![
        screen.clone(),
        portable.clone(),
        repair.clone(),
        task("waiting-work", "Waiting", "x", "2026-01-01T00:00:00Z"),
    ]);
    let goals = vec![
        goal(
            "m1",
            vec![work("z-screen", Phase::Ready), work("a-port", Phase::Ready)],
        ),
        goal(
            "m1",
            vec![work("m-queue", Phase::Ready), {
                let mut blocked = work("waiting-work", Phase::Waiting);
                blocked.why = Some("wait for the API".into());
                blocked
            }],
        ),
    ];
    let threads = [
        thread("z-screen", None, 0),
        thread("a-port", None, 0),
        thread("m-queue", None, 0),
    ];
    let rows = rows(&j, &goals, threads.iter(), &[], &[], None, false);
    assert_eq!(ids(&rows), vec!["m-queue", "a-port", "z-screen"]);
    assert!(
        rows.iter()
            .find(|r| r["task"] == "a-port")
            .is_some_and(|r| r["candidate"] == true)
    );
}

#[test]
fn landing_full_keeps_work_that_resolves_the_blocked_goal() {
    let j = journal(vec![
        task(
            "plain-ac",
            "Docs",
            "no screen change",
            "2026-01-01T00:00:00Z",
        ),
        task(
            "repair-ac",
            "Release repair",
            "no screen change",
            "2026-02-01T00:00:00Z",
        ),
        task("held-work", "Held", "x", "2026-01-01T00:00:00Z"),
    ]);
    let goals = vec![
        goal("m1", vec![work("plain-ac", Phase::Ready)]),
        goal(
            "m1",
            vec![
                work("repair-ac", Phase::Ready),
                work("held-work", Phase::Waiting),
            ],
        ),
    ];
    let rows = rows(
        &j,
        &goals,
        [thread("plain-ac", None, 0), thread("repair-ac", None, 0)].iter(),
        &[],
        &[],
        None,
        true,
    );
    assert_eq!(ids(&rows), vec!["repair-ac"]);
    let plain = rows.iter().find(|r| r["task"] == "plain-ac").unwrap();
    assert!(
        plain["blocked"]
            .as_array()
            .is_some_and(|b| b.iter().any(|x| x["code"] == "landing_full"))
    );
}

#[test]
fn the_oldest_recovery_precedes_newer_plain_work() {
    let mut old = task("z-old", "Recovery", "resume", "2026-12-01T00:00:00Z");
    old.latest_report = Some("r-old".into());
    old.reports.push(Report {
        id: "r-old".into(),
        sortie: "s1".into(),
        basis: Expected {
            mission_revision: 1,
            revision: 1,
            generation: 1,
        },
        actor: "w".into(),
        outcome: crate::journal::types::Outcome::Waiting,
        summary: "waiting on upstream".into(),
        resume_when: Some("upstream answers".into()),
        evidence: vec![],
        commit: None,
        gate: None,
        recorded_at: "2025-01-01T00:00:00Z".into(),
    });
    let new = task("a-new", "New work", "plain", "2026-12-02T00:00:00Z");
    let j = journal(vec![new, old]);
    let mut old_work = work("z-old", Phase::Ready);
    old_work.since = Some("2025-01-01T00:00:00Z".into());
    let mut new_work = work("a-new", Phase::Ready);
    new_work.since = Some("2026-12-02T00:00:00Z".into());
    let goals = vec![goal("m1", vec![old_work, new_work])];
    let rows = rows(
        &j,
        &goals,
        [thread("z-old", None, 0), thread("a-new", None, 0)].iter(),
        &[],
        &[],
        None,
        false,
    );
    assert_eq!(ids(&rows), vec!["z-old", "a-new"]);
    let row = &rows[0];
    assert_eq!(row["goal"]["remaining_count"], 1);
    assert_eq!(row["resume"]["summary"], "waiting on upstream");
    assert_eq!(row["resume"]["resume_when"], "upstream answers");
    assert_eq!(row["resume"]["basis"]["revision"], 1);
}

#[test]
fn ownership_holds_and_taken_work_are_shared_blocked_grounds() {
    let mut held = work("held", Phase::Ready);
    held.start = Some(StartHold {
        kind: "slot",
        by: "w1".into(),
        who: String::new(),
        grounds: "slot_held held: w1 in slot 1".into(),
        next: "w1 takes it".into(),
    });
    let taken_task = {
        let mut t = task("taken", "Taken", "x", "2026-01-01T00:00:00Z");
        t.current_sortie = Some("s1".into());
        t
    };
    let j = journal(vec![
        task("held", "Held", "x", "2026-01-01T00:00:00Z"),
        taken_task,
        task("routed", "Routed", "x", "2026-01-01T00:00:00Z"),
    ]);
    let goals = vec![goal(
        "m1",
        vec![
            held,
            work("taken", Phase::Ready),
            work("routed", Phase::Ready),
        ],
    )];
    let sessions = vec![Session {
        id: "owner".into(),
        engine: "generic".into(),
        provider_session: "p".into(),
        label: "owner".into(),
        registered_at: "0".into(),
    }];
    let rows = rows(
        &j,
        &goals,
        [
            thread("held", None, 0),
            thread("taken", None, 0),
            thread("routed", Some("owner"), 0),
        ]
        .iter(),
        &[],
        &sessions,
        None,
        false,
    );
    let codes = |task: &str| -> Vec<String> {
        rows.iter().find(|r| r["task"] == task).unwrap()["blocked"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|b| b["code"].as_str().map(str::to_owned))
            .collect()
    };
    assert!(codes("held").contains(&"start_held".to_owned()));
    assert!(codes("taken").contains(&"taken".to_owned()));
    assert!(codes("routed").contains(&"routed_elsewhere".to_owned()));
    assert!(ids(&rows).is_empty());
}

#[test]
fn recorded_wait_orders_two_plain_candidates_and_two_recoveries() {
    let mut old_recovery = task("z-rec-old", "Old rec", "resume", "2026-01-01T00:00:00Z");
    old_recovery.latest_report = Some("r1".into());
    old_recovery.reports.push(Report {
        id: "r1".into(),
        sortie: "s1".into(),
        basis: Expected {
            mission_revision: 1,
            revision: 1,
            generation: 1,
        },
        actor: "w".into(),
        outcome: crate::journal::types::Outcome::Waiting,
        summary: "old".into(),
        resume_when: None,
        evidence: vec![],
        commit: None,
        gate: None,
        recorded_at: "2025-01-01T00:00:00Z".into(),
    });
    let mut new_recovery = task("a-rec-new", "New rec", "resume", "2026-01-01T00:00:00Z");
    new_recovery.latest_report = Some("r2".into());
    new_recovery.reports.push(Report {
        id: "r2".into(),
        sortie: "s1".into(),
        basis: Expected {
            mission_revision: 1,
            revision: 1,
            generation: 1,
        },
        actor: "w".into(),
        outcome: crate::journal::types::Outcome::Waiting,
        summary: "new".into(),
        resume_when: None,
        evidence: vec![],
        commit: None,
        gate: None,
        recorded_at: "2026-01-01T00:00:00Z".into(),
    });
    let old_plain = task("z-older", "Older plain", "x", "2025-06-01T00:00:00Z");
    let new_plain = task("a-newer", "Newer plain", "x", "2026-06-01T00:00:00Z");
    let mut old_recovery_work = work("z-rec-old", Phase::Ready);
    old_recovery_work.since = Some("2025-01-01T00:00:00Z".into());
    let mut new_recovery_work = work("a-rec-new", Phase::Ready);
    new_recovery_work.since = Some("2026-01-01T00:00:00Z".into());
    let mut old_plain_work = work("z-older", Phase::Ready);
    old_plain_work.since = Some("2025-06-01T00:00:00Z".into());
    let mut new_plain_work = work("a-newer", Phase::Ready);
    new_plain_work.since = Some("2026-06-01T00:00:00Z".into());
    let j = journal(vec![
        new_plain.clone(),
        old_plain.clone(),
        new_recovery.clone(),
        old_recovery.clone(),
    ]);
    let goals = vec![goal(
        "m1",
        vec![
            old_plain_work,
            new_plain_work,
            old_recovery_work,
            new_recovery_work,
        ],
    )];
    let threads = [
        thread("z-older", None, 0),
        thread("a-newer", None, 0),
        thread("z-rec-old", None, 0),
        thread("a-rec-new", None, 0),
    ];
    let rows = rows(&j, &goals, threads.iter(), &[], &[], None, false);
    assert_eq!(
        ids(&rows),
        vec!["z-rec-old", "a-rec-new", "z-older", "a-newer"]
    );
}

#[test]
fn undecided_work_or_a_failed_gate_makes_the_goal_a_bottleneck() {
    let mut failed = task("failed", "Failed", "x", "2026-01-01T00:00:00Z");
    failed.state.phase = Phase::Reported;
    failed.latest_report = Some("r-bad".into());
    failed.reports.push(Report {
        id: "r-bad".into(),
        sortie: "s1".into(),
        basis: Expected {
            mission_revision: 1,
            revision: 1,
            generation: 1,
        },
        actor: "w".into(),
        outcome: crate::journal::types::Outcome::Delivered,
        summary: "bad".into(),
        resume_when: None,
        evidence: vec![],
        commit: None,
        gate: Some(crate::journal::types::Gate {
            status: GateStatus::Fail,
            observation: "failed".into(),
        }),
        recorded_at: "2026-01-01T00:00:00Z".into(),
    });
    let mut asked = work("asked", Phase::Ready);
    asked.undecided = true;
    let j = journal(vec![
        failed.clone(),
        task("repair", "Repair", "x", "2026-01-01T00:00:00Z"),
        task("sibling", "Sibling", "x", "2026-01-01T00:00:00Z"),
        task("asked", "Asked", "x", "2026-01-01T00:00:00Z"),
        task("plain", "Plain", "x", "2026-01-01T00:00:00Z"),
    ]);
    let goals = vec![
        goal("m1", vec![work("repair", Phase::Ready), asked]),
        goal("m1", vec![work("plain", Phase::Ready)]),
        goal(
            "m1",
            vec![
                work("sibling", Phase::Ready),
                work("failed", Phase::Reported),
            ],
        ),
    ];
    let rows = rows(
        &j,
        &goals,
        [
            thread("repair", None, 0),
            thread("asked", None, 0),
            thread("sibling", None, 0),
            thread("plain", None, 0),
            thread("failed", None, 0),
        ]
        .iter(),
        &[],
        &[],
        None,
        false,
    );
    let blocked = |task: &str| {
        rows.iter()
            .find(|r| r["task"] == task)
            .is_some_and(|r| r["goal"]["blocked"] == true)
    };
    assert!(blocked("repair"));
    assert!(blocked("sibling"));
    assert!(!blocked("plain"));
}
