use super::*;
use serde_json::{Value, json};
use std::process::Command;

mod board;
pub(super) use board::Board;
#[path = "review_liveness_tests.rs"]
mod review_liveness;

const HEAD: &str = "1111111111111111111111111111111111111111";

fn work() -> Work {
    Work {
        task: "task".into(),
        report: "report".into(),
        commit: HEAD.into(),
    }
}

#[test]
fn a_forked_descriptor_does_not_extend_the_previous_pass() {
    let dir = tempfile::tempdir().unwrap();
    let first = lock(dir.path()).unwrap();
    // Like a child between fork and exec, this descriptor shares the lock.
    let _inherited = first.try_clone().unwrap();
    assert!(lock(dir.path()).is_err());
    drop(first);
    let _next = lock(dir.path()).unwrap();
}

#[test]
fn only_the_commissioned_main_manages_a_task() {
    let board = Board::new(&["task"]);
    board.register("former");
    board.register("main");
    board.main("main");
    assert!(queue::manages(&board.db, "main", "task").unwrap());
    assert!(!queue::manages(&board.db, "former", "task").unwrap());
}

#[test]
fn review_replay_rejects_worker_comments_changed_verdicts_and_mismatched_receipts() {
    use crate::storage;

    let board = Board::new(&["ws-open-task", "ws-other-task"]);
    let db = &board.db;
    let work = Work {
        task: "ws-open-task".into(),
        ..work()
    };
    let other = Work {
        task: "ws-other-task".into(),
        ..work.clone()
    };
    for (session, work) in [("former", &work), ("peer", &other)] {
        board.register(session);
        db.execute(
            "UPDATE workspace_threads SET session=?1 WHERE id=?2",
            [session, &work.task],
        )
        .unwrap();
    }
    let post = |actor: &str, detail: &str, verdict: &str| {
        repair::review_comment(
            db,
            board.app(),
            actor,
            &work,
            &json!({"review_detail":detail,"review":verdict}),
        )
    };
    // A participant can submit the exact key and text before becoming main.
    post("former", "worker text", "pass").unwrap();
    board.main("former");
    let said = "2026-12-19T00:00:00Z";
    let selected_for = |name: &str| {
        let threads = crate::threads::all(db).unwrap();
        let notices = notice::notices();
        let projection =
            crate::delivery::project(db, None, &threads, None, true, &notices).unwrap();
        let mut rows = projection.pending.into_iter();
        let row = rows.find(|p| p.thread == other.task && p.session == name);
        let messages = row.map_or_else(Vec::new, |p| p.messages);
        messages.into_iter().map(|m| m.id).collect::<Vec<_>>()
    };
    let counts = || (selected_for("former").len(), selected_for("peer").len());
    let before = counts();
    let evidence = |discussion: &str| {
        json!({
            "reference":"https://github.com/spilist/agent-company/pull/7#issuecomment-1",
            "observation":format!("Reviewed head: {HEAD}, Base: {}, review SHA256 {}, discussion SHA256 {}", "2".repeat(40), "a".repeat(64), storage::digest(discussion.as_bytes()))
        })
    };
    let request = |discussion: &str, records: Value| {
        let receipt = external::Receipt {
            evidence: evidence(discussion),
        };
        let (verdict, detail) =
            receipt.verdict(&json!({"comments":records}), &other.task, &other.report);
        assert_eq!(verdict, "unknown");
        let observed = json!({"review_request":detail});
        repair::review_comment(db, board.app(), "former", &other, &observed).unwrap();
        detail
    };
    let text = request("A", json!([]));
    let after = counts();
    let (id, digest): (String, String) = db
        .query_row(
            "SELECT id,digest FROM workspace_comments WHERE body=?1",
            [&text],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    let version = crate::amendments::version(db, &id, &digest).unwrap();
    db.execute(
        "INSERT INTO workspace_acknowledgements(session,comment,recorded_at,amendment) VALUES('former',?1,?2,?3)",
        rusqlite::params![id, said, version as i64],
    )
    .unwrap();
    assert_eq!((after, counts()), ((before.0 + 1, before.1), before));
    let unknown = json!([{"thread":other.task,"report":other.report,"landing_review":true,"main_at_write":true,"sequence":42,
        "body":json!({"verdict":"unknown","review":evidence("B")}).to_string()}]);
    request("B", json!([]));
    request("A", unknown.clone());
    request("A", unknown);
    assert_eq!(counts(), (before.0 + 1, before.1));
    // A busy main can decide from the board before its next typed delivery.
    // Keep the other discussion and the conversation history, even across a new poll.
    db.execute_batch("SAVEPOINT decision").unwrap();
    let decision = |key: &str, verdict: &str, report: &str, main: bool, discussion: &str| {
        let body = json!({"review":evidence(discussion),"verdict":verdict});
        db.execute(
            "INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest,report)
             SELECT ?1,thread,'former',?2,recorded_at,json_set(source,'$.kind','landing_review','$.record.main',json(?3)),digest,?4
             FROM workspace_comments WHERE id=?5",
            rusqlite::params![key,body.to_string(),main.to_string(),report,id],
        ).unwrap();
    };
    let selected = || selected_for("former");
    let fresh = |discussion: &str, at: i64| {
        let latest = json!([{"thread":other.task,"report":other.report,"landing_review":true,"main_at_write":true,"sequence":at}]);
        let text = request(discussion, latest);
        format!("review-needed-{}", storage::digest(text.as_bytes()))
    };
    let initial = selected();
    let [a] = initial.as_slice() else {
        panic!("{initial:?}")
    };
    decision("other-report", "pass", "unrelated", true, "A");
    decision("worker-pass", "pass", &other.report, false, "A");
    decision("replaced-pass", "pass", &other.report, true, "B");
    assert_eq!(selected(), initial);
    decision("main-pass", "pass", &other.report, true, "A");
    assert!(selected().is_empty());
    let edit = |comment: &str| {
        db.execute("INSERT INTO workspace_amendments(id,comment,body,recorded_at,source,digest)
            SELECT 'edit-'||id,id,body,recorded_at,source,digest FROM workspace_comments WHERE id=?1", [comment]).unwrap()
    };
    edit("main-pass");
    assert_eq!(selected(), initial);
    decision("uncertain", "unknown", &other.report, true, "A");
    assert_eq!(selected(), initial);
    decision("blocked", "blocker", &other.report, true, "A");
    assert!(selected().is_empty());
    let at = db.last_insert_rowid();
    let requests = ["C", "D", "E"].map(|discussion| fresh(discussion, at));
    assert_eq!(selected(), requests[2..]);
    decision("new-pass", "pass", &other.report, true, "E");
    let at = db.last_insert_rowid();
    assert!(selected().is_empty());
    edit(&requests[0]);
    assert_eq!(selected(), requests[..1]);
    let restored = fresh("A", at);
    assert_ne!(&restored, a);
    assert_eq!(selected(), [requests[0].clone(), restored]);
    let mut retained = selected();
    for (from, to) in [
        ("/pull/7#", "/pull/8#"),
        ("report report.", "report another."),
        ("Read the review", "Skip the review"),
        (&other.task, "another"),
    ] {
        let different = text.replace(from, to);
        repair::review_comment(
            db,
            board.app(),
            "former",
            &other,
            &json!({"review_request":different}),
        )
        .unwrap();
        retained.push(format!(
            "review-needed-{}",
            storage::digest(different.as_bytes())
        ));
    }
    assert_eq!(selected(), retained);
    decision("last-pass", "pass", &other.report, true, "A");
    retained.remove(1);
    assert_eq!(selected(), retained);
    db.execute_batch("ROLLBACK TO decision; RELEASE decision")
        .unwrap();
    post("former", "main text", "pass").unwrap();
    let kind =
        "SELECT json_extract(source,'$.kind') FROM workspace_comments WHERE body LIKE '%main text'";
    let kind: String = db.query_row(kind, [], |r| r.get(0)).unwrap();
    assert_eq!(
        kind, "landing_review",
        "a review answers no commander message"
    );
    for result in [
        post("former", "worker text", "pass"),
        post("successor", "worker text", "pass"),
        post("successor", "main text", "blocker"),
    ] {
        assert_eq!(result.unwrap_err().to_string(), storage::DIFFERENT_INPUT);
    }
    post("successor", "main text", "pass").unwrap();
    let key: String = db
        .query_row(
            "SELECT id FROM workspace_comments WHERE body LIKE '%main text'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let delete = "DELETE FROM workspace_comments WHERE id=?1";
    let mutations: &[&[&str]] = &[
        &[
            "UPDATE workspace_requests SET receipt=json_set(receipt,'$.result.thread','other') WHERE key=?1",
        ],
        &["UPDATE workspace_comments SET body='other' WHERE id=?1"],
        &["UPDATE workspace_comments SET thread='other' WHERE id=?1"],
        &["DELETE FROM workspace_requests WHERE key=?1"],
        &[delete],
        &[
            delete,
            "UPDATE workspace_requests SET receipt='{}' WHERE key=?1",
        ],
    ];
    for changes in mutations {
        db.execute_batch("SAVEPOINT damage").unwrap();
        for statement in *changes {
            assert_eq!(db.execute(statement, [&key]).unwrap(), 1);
        }
        for main in ["former", "successor"] {
            assert_eq!(
                post(main, "main text", "pass").unwrap_err().to_string(),
                storage::DIFFERENT_INPUT,
                "{main} {changes:?}"
            );
        }
        db.execute_batch("ROLLBACK TO damage; RELEASE damage")
            .unwrap();
    }
    let amendment = serde_json::from_value(json!({"key":"edit","actor":"former","command":{
        "operation":"amend","thread":work.task,"comment":key,"body":"Clarified"}}))
    .unwrap();
    crate::amendments::execute(db, &amendment, said).unwrap();
    post("successor", "main text", "pass").unwrap();
    assert_eq!(
        crate::amendments::latest(db, &key).unwrap().unwrap().body,
        "Clarified"
    );
}

#[test]
fn timed_out_provider_kills_descendant_before_delayed_effect() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("provider");
    let effect = dir.path().join("effect");
    crate::test_process::fixture(&script, "unit-delay");
    assert!(
        bounded_for(
            Command::new(script),
            b"",
            std::time::Duration::from_millis(200)
        )
        .is_err()
    );
    std::thread::sleep(std::time::Duration::from_millis(1200));
    assert!(
        !effect.exists(),
        "nested child performed an effect after timeout"
    );
}

mod provider_tests;

#[test]
fn a_change_in_any_notice_source_moves_what_delivery_compares() {
    let db = rusqlite::Connection::open_in_memory().unwrap();
    let sources = || (notice::notices::<()>().sources)(&db).unwrap();
    let mut seen = sources();
    assert!(seen.is_empty(), "a store without landing still delivers");
    for change in [
        "CREATE TABLE workspace_schedule_runs(finished_at); INSERT INTO workspace_schedule_runs VALUES(1)",
        "UPDATE workspace_schedule_runs SET finished_at=2",
        "CREATE TABLE landing_progress(task,report,status); INSERT INTO landing_progress VALUES('t','r','active')",
        "UPDATE landing_progress SET status='done'",
        "CREATE TABLE landing_checks(report,snapshot); INSERT INTO landing_checks VALUES('r','a')",
        "UPDATE landing_checks SET snapshot='b'",
    ] {
        db.execute_batch(change).unwrap();
        let now = sources();
        assert_ne!(now, seen, "{change}");
        seen = now;
    }
}
