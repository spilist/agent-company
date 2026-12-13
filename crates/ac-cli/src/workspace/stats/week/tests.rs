use super::*;
use crate::journal::generated::State;
use crate::journal::types::{Command, Entry, Expected, Receipt, Request};

const TASK: &str = "task-a";

fn at(minute: i64) -> String {
    stamp(seconds("2026-12-10T10:00:00Z").unwrap() + minute * 60)
}

fn entry(sequence: i64, key: &str, actor: &str, phase: Phase, minute: i64) -> Entry {
    let expected = Expected {
        mission_revision: 1,
        revision: 1,
        generation: 0,
    };
    Entry {
        sequence,
        request: Request {
            key: key.into(),
            actor: actor.into(),
            command: Command::Cancel {
                task: TASK.into(),
                expected,
                reason: "test".into(),
            },
        },
        receipt: Receipt {
            key: key.into(),
            object: TASK.into(),
            mission_revision: 1,
            state: Some(State {
                phase,
                revision: 1,
                generation: 0,
            }),
            recorded_at: at(minute),
        },
    }
}

fn journal(observed: i64, phases: &[(&str, &str, Phase, i64)]) -> Journal {
    Journal {
        schema: "ac.journal.v1",
        store: "test".into(),
        observed_at: at(observed),
        missions: vec![],
        tasks: vec![crate::workspace::stats::tests::task(vec![], vec![])],
        entries: (phases.iter().enumerate())
            .map(|(i, &(key, actor, phase, minute))| entry(i as i64, key, actor, phase, minute))
            .collect(),
    }
}

fn question(respondent: Respondent, asked: i64, closed: Option<i64>) -> Asked {
    Asked {
        task: TASK.into(),
        respondent,
        asked_at: at(asked),
        closed_at: closed.map(at),
        answered: closed.is_some(),
    }
}

#[test]
fn a_wait_lasts_from_entering_waiting_to_the_next_start() {
    // Two waits in a row (the second may be an uncertain report) are one wait from the first.
    let week = project(
        &journal(
            100,
            &[
                ("take-1", "worker", Phase::Running, 0),
                ("wait-1", "worker", Phase::Waiting, 10),
                ("wait-2", "worker", Phase::Waiting, 12),
                ("ready", "main", Phase::Ready, 40),
                ("take-2", "worker-2", Phase::Running, 41),
            ],
        ),
        &[],
    )
    .unwrap();
    assert_eq!((week.resumed.count, week.resumed.seconds), (1, 31 * 60));
    let wait = &week.waits[0];
    assert_eq!((wait.report.as_str(), wait.end), ("wait-1", "running"));
    assert_eq!(wait.ended_by.as_deref(), Some("worker-2"));
    // Nothing names a holder before the task was made ready; main gets nothing.
    assert_eq!(
        (wait.held.unattributed, wait.held.released, wait.held.main),
        (30 * 60, 60, 0)
    );
}

#[test]
fn a_report_from_the_same_worker_ends_the_wait() {
    let week = project(
        &journal(
            200,
            &[
                ("take-1", "worker", Phase::Running, 0),
                ("wait-1", "worker", Phase::Waiting, 10),
                ("report-1", "worker", Phase::Reported, 11),
                ("take-2", "worker", Phase::Running, 70),
            ],
        ),
        &[],
    )
    .unwrap();
    assert_eq!((week.resumed.count, week.resumed.seconds), (1, 60));
    assert_eq!(week.waits[0].end, "reported");
}

#[test]
fn a_cancelled_wait_ends_without_a_worker_and_an_open_one_counts_up_to_now() {
    let cancelled = journal(
        100,
        &[
            ("take-1", "worker", Phase::Running, 0),
            ("wait-1", "worker", Phase::Waiting, 10),
            ("cancel", "main", Phase::Cancelled, 30),
        ],
    );
    let week = project(&cancelled, &[]).unwrap();
    assert_eq!(
        (week.ended.count, week.ended.seconds, week.open.count),
        (1, 20 * 60, 0)
    );
    let open = journal(
        100,
        &[
            ("take-1", "worker", Phase::Running, 0),
            ("wait-1", "worker", Phase::Waiting, 10),
        ],
    );
    let week = project(&open, &[]).unwrap();
    assert_eq!((week.open.count, week.open.seconds), (1, 90 * 60));
    assert_eq!(
        (week.waits[0].end, week.waits[0].ended_at.as_deref()),
        ("open", None)
    );
}

#[test]
fn only_the_part_inside_the_seven_days_counts() {
    let week_minutes = 7 * 24 * 60;
    let week = project(
        &journal(
            week_minutes + 30,
            &[
                ("take-1", "worker", Phase::Running, 0),
                ("wait-1", "worker", Phase::Waiting, 1),
                ("take-2", "worker", Phase::Running, 5),
                ("wait-2", "worker", Phase::Waiting, 10),
                ("take-3", "worker", Phase::Running, 60),
            ],
        ),
        &[],
    )
    .unwrap();
    // The window starts at minute 30: the first wait ended before it, the second is cut at its start.
    assert_eq!((week.resumed.count, week.resumed.seconds), (1, 30 * 60));
}

#[test]
fn an_open_question_names_its_respondent_and_an_answer_releases_the_wait() {
    let phases = [
        ("take-1", "worker", Phase::Running, 0),
        ("wait-1", "worker", Phase::Waiting, 10),
        ("ready", "main", Phase::Ready, 60),
        ("take-2", "worker", Phase::Running, 70),
    ];
    // Asked before the wait, answered inside it; a question to main overlaps the commander's.
    let asked = [
        question(Respondent::Commander, 5, Some(20)),
        question(Respondent::Main, 15, Some(30)),
        question(Respondent::Commander, 50, None),
    ];
    let week = project(&journal(100, &phases), &asked).unwrap();
    let held = &week.waits[0].held;
    // 10-20 commander, 20-30 main, 30-50 released by the answer at 20, 50-70 commander (still open).
    assert_eq!(
        (held.commander, held.main, held.released, held.unattributed),
        (30 * 60, 10 * 60, 20 * 60, 0)
    );
    assert_eq!(week.held.main, 10 * 60);
}

#[test]
fn a_wait_shorter_than_a_second_still_counts() {
    let week = project(
        &journal(
            100,
            &[
                ("take-1", "worker", Phase::Running, 0),
                ("wait-1", "worker", Phase::Waiting, 10),
                ("take-2", "worker", Phase::Running, 10),
            ],
        ),
        &[],
    )
    .unwrap();
    assert_eq!((week.resumed.count, week.resumed.seconds), (1, 0));
}

#[test]
fn a_question_to_anyone_but_the_commander_or_main_names_nobody() {
    let phases = [
        ("take-1", "worker", Phase::Running, 0),
        ("wait-1", "worker", Phase::Waiting, 10),
        ("take-2", "worker", Phase::Running, 40),
    ];
    let week = project(
        &journal(100, &phases),
        &[question(Respondent::Other, 10, None)],
    )
    .unwrap();
    let held = &week.waits[0].held;
    assert_eq!(
        (held.main, held.commander, held.unattributed),
        (0, 0, 30 * 60)
    );
}

#[test]
fn main_is_whoever_held_main_when_the_question_was_asked() {
    let db = rusqlite::Connection::open_in_memory().unwrap();
    db.execute_batch(
        "CREATE TABLE workspace_requests(sequence INTEGER PRIMARY KEY, key TEXT NOT NULL UNIQUE, request TEXT NOT NULL, receipt TEXT NOT NULL);
         INSERT INTO workspace_requests(key, request, receipt) VALUES
           ('bind-a', '{\"command\":{\"operation\":\"bind\",\"commission\":\"main\",\"session\":\"session-a\"}}', '{}'),
           ('ask-1', '{\"command\":{\"operation\":\"question\"}}', '{}'),
           ('bind-b', '{\"command\":{\"operation\":\"bind\",\"commission\":\"main\",\"session\":\"session-b\"}}', '{}'),
           ('ask-2', '{\"command\":{\"operation\":\"question\"}}', '{}');",
    )
    .unwrap();
    crate::workspace::delivery::main_history::ensure(&db).unwrap();
    // Asked of A while A held main; asked of B before B took main; and the reverse after.
    assert!(held_main(&db, "ask-1", "session-a").unwrap());
    assert!(!held_main(&db, "ask-1", "session-b").unwrap());
    assert!(held_main(&db, "ask-2", "session-b").unwrap());
    assert!(!held_main(&db, "ask-2", "session-a").unwrap());
}
