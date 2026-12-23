use super::*;
use serde_json::json;

fn db() -> Connection {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch(
            "CREATE TABLE workspace_comments(sequence INTEGER PRIMARY KEY, id TEXT, thread TEXT, actor TEXT, body TEXT, recorded_at TEXT, source TEXT NOT NULL DEFAULT '{}');
             CREATE TABLE workspace_questions(sequence INTEGER PRIMARY KEY, id TEXT, thread TEXT, document TEXT);",
        )
        .unwrap();
    db
}
const NOW: &str = "2026-12-19T12:00:00Z";

fn sample() -> Value {
    json!({"at":"2026-12-19T10:00:00Z","goals":{"g":{"open":{"a":{},"b":{},"c":{}}},"quiet":{"open":{}}},
          "checks":{"s1":{"goal":"g","task":"a","state":"outstanding","since":"2026-12-19T01:00:00Z","latest_main_comment":null,"next":"Check pickup"},
                    "s2":{"goal":"g","task":"b","state":"watching","since":"2026-12-19T09:00:00Z","latest_main_comment":null}},
          "reports":{}, "departures":{"r0":{"goal":"quiet","state":"assessed","assessment":{"id":"a1","verdict":"accept"}},"r1":{"goal":"g","state":"assessed","assessment":{"id":"a2","verdict":"reject"}}}})
}

/// Reads one goal of the fixture sample after `edit`.
fn check(goal: &str, edit: impl FnOnce(&mut Value)) -> GoalCheck {
    let mut s = sample();
    edit(&mut s);
    read_goal(&db(), Some(&s), goal, NOW, false).unwrap()
}

fn comment(db: &Connection, id: &str, thread: &str, actor: &str) {
    db.execute(
        "INSERT INTO workspace_comments(id,thread,actor,body,recorded_at) VALUES(?1,?2,?3,'Checked the queue.','2026-12-19T09:30:00Z')",
        [id, thread, actor],
    )
    .unwrap();
}

#[test]
fn a_missing_late_or_uncertain_sample_is_never_clear() {
    let (db, late) = (db(), "2026-12-19T14:00:00Z");
    let sample = sample();
    for (sample, goal, now, uncertain, state) in [
        (None, "g", NOW, false, "unobserved"),
        (None, "g", NOW, true, "uncertain"),
        (Some(&sample), "new", NOW, false, "unobserved"),
        (Some(&sample), "new", late, false, "stale"),
        (Some(&sample), "new", NOW, true, "uncertain"),
        (Some(&sample), "g", late, false, "stale"),
        (Some(&sample), "g", NOW, true, "uncertain"),
    ] {
        let c = read_goal(&db, sample, goal, now, uncertain).unwrap();
        assert_eq!(c.state, state, "{goal} {now} {uncertain}");
        if goal == "new" {
            assert_eq!((c.at, c.age_seconds), (None, None));
        }
    }
    let damaged: [fn(&mut Value); 2] = [
        |s| s["goals"]["g"] = json!({"closed":false}),
        |s| s["checks"] = json!(null),
    ];
    for edit in damaged {
        let c = check("g", edit);
        assert_eq!(
            (c.state, c.at.as_deref()),
            ("uncertain", Some("2026-12-19T10:00:00Z"))
        );
    }
}

#[test]
fn every_open_task_is_counted_once_and_a_stall_outranks_the_rest() {
    let c = check("g", |_| ());
    assert_eq!(
        (c.state, c.stalled, c.watching, c.unconfirmed, c.silent),
        ("stalled", 1, 1, 1, 1)
    );
    assert_eq!((c.unrouted, c.recovered), (0, 0));
    assert_eq!(c.oldest_since.as_deref(), Some("2026-12-19T01:00:00Z"));
    assert_eq!(c.items.len(), 2);

    let c = check("g", |s| {
        s["checks"]["s1"]["state"] = json!("awaiting route")
    });
    assert_eq!((c.stalled, c.unrouted), (1, 1));

    // Two rows for one task do not cover the task without a row.
    let c = check("g", |s| s["checks"]["s2"]["task"] = json!("a"));
    assert_eq!(
        (c.stalled, c.watching, c.unconfirmed, c.items.len()),
        (1, 0, 2, 1)
    );

    let c = check("g", |s| {
        s["goals"]["g"]["open"]["w"] = json!({"phase":"waiting"});
    });
    assert_eq!(c.unconfirmed, 1);
    let waiting = c.items.iter().find(|i| i.task == "w").unwrap();
    assert_eq!(waiting.state, "waiting");
}

#[test]
fn only_a_real_comment_on_stalled_work_counts_as_a_move() {
    let db = db();
    let mut s = sample();
    s["checks"]["s1"]["latest_main_comment"] = json!("orphaned-comment");
    comment(&db, "m2", "b", "main");
    let c = read_goal(&db, Some(&s), "g", NOW, false).unwrap();
    assert_eq!((c.commented, c.silent, c.moved), (0, 1, None));
    assert_eq!(c.items[0].comment, None);
    assert!(c.items[1].comment.is_some());

    comment(&db, "m1", "a", "commander");
    let c = read_goal(&db, Some(&s), "g", NOW, false).unwrap();
    assert_eq!((c.commented, c.silent), (1, 0));
    let moved = c.moved.unwrap();
    assert_eq!((moved.by.as_str(), moved.id.as_str()), ("commander", "m1"));
    assert_eq!(c.items[0].comment.as_ref().unwrap().id, "m1");
}

#[test]
fn only_accepted_assessed_departures_count_as_recovery() {
    let c = check("quiet", |s| {
        let mut left = |id: &str, state: &str, assessment: Value| {
            s["departures"][id] = json!({"goal":"quiet","state":state,"assessment":assessment});
        };
        left("r2", "assessed", json!({"verdict":"accept"}));
        left("r3", "departed", json!({"id":"a2","verdict":"accept"}));
        left("r4", "assessed", json!({"id":"a3","verdict":"reject"}));
    });
    assert_eq!((c.state, c.recovered), ("recovered", 1));
}

#[test]
fn hold_reason_holder_and_next_action_are_kept_per_task() {
    let db = db();
    db.execute(
        "INSERT INTO workspace_questions(id,thread,document) VALUES('q1','a','{}')",
        [],
    )
    .unwrap();
    let mut s = sample();
    for (row, pause) in [
        ("s1", json!({"hold":"Wait for the gate","by":"worker-b"})),
        (
            "s2",
            json!({"question":"q1","respondent":"commander","answer":null,"state":"asked"}),
        ),
    ] {
        s["checks"][row]["state"] = json!("paused");
        s["checks"][row]["pause"] = pause;
    }
    let c = read_goal(&db, Some(&s), "g", NOW, false).unwrap();
    let held = c.items[0].hold.as_ref().unwrap();
    assert_eq!(c.items[0].next.as_deref(), Some("Check pickup"));
    assert_eq!(
        (held.reason.as_deref(), held.by.as_deref()),
        (Some("Wait for the gate"), Some("worker-b"))
    );
    let asked = c.items[1].hold.as_ref().unwrap();
    assert_eq!(
        (
            asked.question.as_deref(),
            asked.respondent.as_deref(),
            asked.thread.as_deref()
        ),
        (Some("q1"), Some("commander"), Some("a"))
    );
}
