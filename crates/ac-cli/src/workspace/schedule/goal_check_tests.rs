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

#[test]
fn a_goal_without_a_sample_is_never_clear() {
    let db = db();
    assert_eq!(
        read_goal(&db, None, "g", NOW, false).unwrap().state,
        "unobserved"
    );
    let s = sample();
    let c = read_goal(&db, Some(&s), "new", NOW, false).unwrap();
    assert_eq!((c.state, c.at, c.age_seconds), ("unobserved", None, None));
    let late = read_goal(&db, Some(&s), "new", "2026-12-19T14:00:00Z", false).unwrap();
    assert_eq!(
        (late.state, late.at, late.age_seconds),
        ("stale", None, None)
    );
    let missing = read_goal(&db, Some(&s), "new", NOW, true).unwrap();
    assert_eq!((missing.state, missing.at), ("uncertain", None));
}

#[test]
fn a_stalled_item_is_not_hidden_by_a_watching_one_or_an_unconfirmed_one() {
    let db = db();
    let c = read_goal(&db, Some(&sample()), "g", NOW, false).unwrap();
    assert_eq!(
        (c.state, c.stalled, c.watching, c.unconfirmed, c.silent),
        ("stalled", 1, 1, 1, 1)
    );
    assert_eq!(c.oldest_since.as_deref(), Some("2026-12-19T01:00:00Z"));
    assert_eq!(c.items.len(), 2);
}

#[test]
fn a_missing_next_sample_or_a_dangling_run_overrides_the_last_good_one() {
    let db = db();
    let late = "2026-12-19T14:00:00Z";
    assert_eq!(
        read_goal(&db, Some(&sample()), "g", late, false)
            .unwrap()
            .state,
        "stale"
    );
    assert_eq!(
        read_goal(&db, Some(&sample()), "g", NOW, true)
            .unwrap()
            .state,
        "uncertain"
    );
    assert_eq!(
        read_goal(&db, None, "g", NOW, true).unwrap().state,
        "uncertain"
    );
}

#[test]
fn a_live_comment_lead_names_who_moved_and_accepted_departure_is_recovery() {
    let db = db();
    db.execute(
            "INSERT INTO workspace_comments(sequence,id,thread,actor,body,recorded_at) VALUES(1,'m1','a','commander','Checked the queue.','2026-12-19T09:30:00Z')",
            [],
        )
        .unwrap();
    let c = read_goal(&db, Some(&sample()), "g", NOW, false).unwrap();
    assert_eq!((c.commented, c.silent), (1, 0));
    let moved = c.moved.clone().unwrap();
    assert_eq!((moved.by.as_str(), moved.id.as_str()), ("commander", "m1"));
    assert_eq!(c.items[0].comment.clone().unwrap().id, "m1");
    let q = read_goal(&db, Some(&sample()), "quiet", NOW, false).unwrap();
    assert_eq!((q.state, q.recovered), ("recovered", 1));
}

#[test]
fn an_unresolved_comment_is_not_activity_and_a_watched_comment_is_not_a_move() {
    let db = db();
    db.execute(
            "INSERT INTO workspace_comments(sequence,id,thread,actor,body,recorded_at) VALUES(1,'m2','b','main','memo','2026-12-19T09:30:00Z')",
            [],
        )
        .unwrap();
    let mut s = sample();
    s["checks"]["s1"]["latest_main_comment"] = json!("orphaned-comment");
    let c = read_goal(&db, Some(&s), "g", NOW, false).unwrap();
    assert_eq!((c.commented, c.silent, c.moved.clone()), (0, 1, None));
    assert_eq!(c.items[0].comment, None);
    assert!(c.items[1].comment.is_some());
    assert_eq!(c.recovered, 0);
}

#[test]
fn items_with_no_main_to_notify_are_counted_apart_from_noticed_ones() {
    let db = db();
    let mut s = sample();
    s["checks"]["s1"]["state"] = json!("awaiting route");
    let c = read_goal(&db, Some(&s), "g", NOW, false).unwrap();
    assert_eq!((c.stalled, c.unrouted), (1, 1));
}

#[test]
fn duplicate_rows_do_not_cover_a_missing_open_task() {
    let db = db();
    let mut s = sample();
    s["checks"]["s2"] = json!({"goal":"g","task":"a","state":"awaiting route","since":"2026-12-19T09:00:00Z","latest_main_comment":null});
    let c = read_goal(&db, Some(&s), "g", NOW, false).unwrap();
    assert_eq!(
        (c.stalled, c.watching, c.unconfirmed, c.items.len()),
        (1, 0, 2, 1)
    );
}

#[test]
fn only_accepted_assessed_departures_count_as_recovery() {
    let db = db();
    let mut s = sample();
    s["departures"]["r2"] =
        json!({"goal":"quiet","state":"assessed","assessment":{"verdict":"accept"}});
    s["departures"]["r3"] = json!({"goal":"quiet","state":"departed"});
    s["departures"]["r4"] =
        json!({"goal":"quiet","state":"assessed","assessment":{"id":"a3","verdict":"reject"}});
    let q = read_goal(&db, Some(&s), "quiet", NOW, false).unwrap();
    assert_eq!((q.state, q.recovered), ("recovered", 1));
}

#[test]
fn hold_reason_holder_and_next_action_are_kept_per_task() {
    let db = db();
    db.execute(
        "INSERT INTO workspace_questions(sequence,id,thread,document) VALUES(1,'q1','a','{}')",
        [],
    )
    .unwrap();
    let mut s = sample();
    s["checks"]["s1"]["state"] = json!("paused");
    s["checks"]["s1"]["pause"] = json!({"hold":"Wait for the gate","by":"worker-b"});
    s["checks"]["s2"]["state"] = json!("paused");
    s["checks"]["s2"]["pause"] =
        json!({"question":"q1","respondent":"commander","answer":null,"state":"asked"});
    let c = read_goal(&db, Some(&s), "g", NOW, false).unwrap();
    let a = &c.items[0];
    assert_eq!(
        (
            a.next.as_deref(),
            a.hold.as_ref().unwrap().reason.as_deref(),
            a.hold.as_ref().unwrap().by.as_deref()
        ),
        (
            Some("Check pickup"),
            Some("Wait for the gate"),
            Some("worker-b")
        )
    );
    let b = &c.items[1];
    let hold = b.hold.as_ref().unwrap();
    assert_eq!(
        (
            hold.question.as_deref(),
            hold.respondent.as_deref(),
            hold.thread.as_deref()
        ),
        (Some("q1"), Some("commander"), Some("a"))
    );
}

#[test]
fn a_missing_open_object_is_uncertain() {
    let db = db();
    let mut s = sample();
    s["goals"]["g"] = json!({"closed":false});
    let c = read_goal(&db, Some(&s), "g", NOW, false).unwrap();
    assert_eq!(
        (c.state, c.at.as_deref()),
        ("uncertain", Some("2026-12-19T10:00:00Z"))
    );
}

#[test]
fn waiting_open_work_is_not_unchecked_and_keeps_its_item() {
    let db = db();
    let mut s = sample();
    s["goals"]["g"]["open"]["w"] = json!({"phase":"waiting"});
    let c = read_goal(&db, Some(&s), "g", NOW, false).unwrap();
    assert_eq!(c.unconfirmed, 1);
    assert_eq!(
        c.items
            .iter()
            .find(|i| i.task == "w")
            .map(|i| i.state.as_str()),
        Some("waiting")
    );
}

#[test]
fn a_sample_with_missing_buckets_is_uncertain() {
    let db = db();
    let mut s = sample();
    s["checks"] = json!(null);
    let c = read_goal(&db, Some(&s), "g", NOW, false).unwrap();
    assert_eq!(
        (c.state, c.at.as_deref()),
        ("uncertain", Some("2026-12-19T10:00:00Z"))
    );
}
