use super::promise_candidates;
use super::promise_detection::{Assessment, Classification, Judge};
use super::promise_screening::screen;
use super::promise_screening_tests::{Fake, apply, comment, main_thread, promise, register, shown};
use rusqlite::Connection;
use serde_json::json;
use std::cell::RefCell;

#[test]
fn a_mid_page_judge_failure_keeps_earlier_results_and_resumes_without_losing_the_page() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    register(root, "worker-a");
    let thread = main_thread(root, "req", "Fix both.");
    comment(root, "says-a", "worker-a", &thread, "I will fix the first.");
    comment(
        root,
        "says-b",
        "worker-a",
        &thread,
        "I will fix the second.",
    );
    struct FailsSecond {
        calls: RefCell<Vec<String>>,
    }
    impl Judge for FailsSecond {
        fn assess(&self, text: &str) -> super::Result<Assessment> {
            self.calls.borrow_mut().push(text.to_owned());
            if text == "I will fix the second." {
                return Err("judge unavailable".into());
            }
            Ok(Assessment {
                classification: Classification::Promise,
                probability: 0.9,
            })
        }
    }
    let failing = FailsSecond {
        calls: RefCell::new(Vec::new()),
    };
    assert!(screen(root, &failing, "eval-partial").is_err());
    assert_eq!(failing.calls.borrow().len(), 2);
    let db = Connection::open(root.join("journal.sqlite3")).unwrap();
    let done: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM workspace_promise_screenings WHERE status='done' AND evaluator='eval-partial'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let pending: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM workspace_promise_screenings WHERE status='pending'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!((done, pending), (1, 1));
    drop(db);
    let retry = Fake::new(&[
        ("I will fix the first.", Classification::Promise, 0.9),
        ("I will fix the second.", Classification::Promise, 0.9),
    ]);
    screen(root, &retry, "eval-partial").unwrap();
    assert_eq!(
        retry.calls.borrow().as_slice(),
        ["I will fix the second.".to_owned()]
    );
    let open = shown(root)["promise_findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["status"] == "open")
        .count();
    assert_eq!(open, 2);
}

#[test]
fn amendment_paging_uses_a_tie_cursor_and_does_not_skip_later_comments() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    register(root, "worker-a");
    let thread = main_thread(root, "req", "Fix both.");
    comment(root, "says-a", "worker-a", &thread, "I will fix A.");
    comment(root, "says-b", "worker-a", &thread, "I will fix B.");
    apply(
        root,
        "amend-req",
        "commander",
        json!({"operation":"amend","thread":thread,"comment":"req","body":"Fix both now."}),
    );
    let db = Connection::open(root.join("journal.sqlite3")).unwrap();
    let page1 = promise_candidates::workspace(&db, 1_000_000, 0, 0, 1).unwrap();
    assert_eq!(page1.candidates.len(), 1);
    assert_eq!(page1.candidates[0].utterance_ref, "says-a");
    assert!(page1.next_amendment > 0);
    let page2 = promise_candidates::workspace(
        &db,
        1_000_000,
        page1.next_amendment,
        page1.next_amendment_seq,
        1,
    )
    .unwrap();
    assert_eq!(page2.candidates.len(), 1);
    assert_eq!(page2.candidates[0].utterance_ref, "says-b");
}

#[test]
fn a_paraphrased_promise_clears_a_single_utterance_but_not_a_distinct_second_one() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    register(root, "worker-a");
    let thread = main_thread(root, "req", "Fix it.");
    comment(root, "says-a", "worker-a", &thread, "I will fix it.");
    promise(root, "record-a", &thread, "req", "Fix the board next week.");
    let judge = Fake::new(&[("I will fix it.", Classification::Promise, 0.9)]);
    screen(root, &judge, "eval-paraphrase").unwrap();
    assert!(judge.calls.borrow().is_empty());
    assert!(
        !shown(root)["promise_findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["status"] == "open")
    );
    let dir2 = tempfile::tempdir().unwrap();
    let root2 = dir2.path();
    register(root2, "worker-a");
    let thread2 = main_thread(root2, "req2", "Fix both.");
    comment(
        root2,
        "says-1",
        "worker-a",
        &thread2,
        "I will fix the first.",
    );
    comment(
        root2,
        "says-2",
        "worker-a",
        &thread2,
        "I will fix the second.",
    );
    promise(
        root2,
        "record-1",
        &thread2,
        "req2",
        "Fix the board next week.",
    );
    let judge2 = Fake::new(&[
        ("I will fix the first.", Classification::Promise, 0.9),
        ("I will fix the second.", Classification::Promise, 0.9),
    ]);
    screen(root2, &judge2, "eval-paraphrase2").unwrap();
    assert_eq!(judge2.calls.borrow().len(), 2);
    assert_eq!(
        shown(root2)["promise_findings"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| f["status"] == "open")
            .count(),
        2
    );
}

#[test]
fn an_older_source_digest_promise_does_not_suppress_a_new_source_version() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    register(root, "worker-a");
    let thread = main_thread(root, "req", "Fix it.");
    comment(root, "says-a", "worker-a", &thread, "I will fix it.");
    promise(root, "record-1", &thread, "req", "I will fix it.");
    apply(
        root,
        "amend-req",
        "commander",
        json!({"operation":"amend","thread":thread,"comment":"req","body":"Fix it now."}),
    );
    let judge = Fake::new(&[("I will fix it.", Classification::Promise, 0.9)]);
    screen(root, &judge, "eval-new-source").unwrap();
    assert_eq!(judge.calls.borrow().len(), 1);
    assert!(
        shown(root)["promise_findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["status"] == "open" && f["source_text"] == "Fix it now.")
    );
}

#[test]
fn two_distinct_utterances_are_not_hidden_by_an_interpretation() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    register(root, "worker-a");
    let thread = main_thread(root, "req", "Do two things.");
    comment(root, "says-1", "worker-a", &thread, "I will do A.");
    comment(root, "says-2", "worker-a", &thread, "I will do B.");
    let db = Connection::open(root.join("journal.sqlite3")).unwrap();
    let req_digest: String = db
        .query_row(
            "SELECT digest FROM workspace_comments WHERE id='req'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    db.execute(
        "INSERT INTO workspace_interpretations(id,thread,document) VALUES (?1,?2,?3)",
        rusqlite::params![
            "interp-two",
            thread,
            json!({"source":{"session":"ac.workspace","event":"req","snapshot":req_digest},"kind":"work","object":"task-two"}).to_string()
        ],
    )
    .unwrap();
    drop(db);
    let judge = Fake::new(&[
        ("I will do A.", Classification::Promise, 0.9),
        ("I will do B.", Classification::Promise, 0.9),
    ]);
    screen(root, &judge, "eval-two").unwrap();
    assert_eq!(judge.calls.borrow().len(), 2);
    assert_eq!(
        shown(root)["promise_findings"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| f["status"] == "open")
            .count(),
        2
    );
}

#[test]
fn evaluator_change_supersedes_old_rows_without_hiding_unrescanned_findings() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    register(root, "worker-a");
    let thread = main_thread(root, "req", "Fix it.");
    comment(root, "says-a", "worker-a", &thread, "I will fix it.");
    let first = Fake::new(&[("I will fix it.", Classification::Promise, 0.9)]);
    screen(root, &first, "eval-old").unwrap();
    let second = Fake::new(&[("I will fix it.", Classification::Promise, 0.9)]);
    screen(root, &second, "eval-new").unwrap();
    let view = shown(root);
    let findings = view["promise_findings"].as_array().unwrap();
    assert!(
        findings
            .iter()
            .any(|f| f["evaluator"] == "eval-new" && f["status"] == "open")
    );
    assert!(
        findings
            .iter()
            .any(|f| f["evaluator"] == "eval-old" && f["status"] == "superseded")
    );
}

#[test]
fn dismissal_is_append_only_and_prevents_a_new_evaluator_from_rejudging() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    register(root, "worker-a");
    register(root, "worker-b");
    let thread = main_thread(root, "req", "Fix it.");
    comment(root, "says-a", "worker-a", &thread, "I will fix it.");
    let judge = Fake::new(&[("I will fix it.", Classification::Promise, 0.9)]);
    screen(root, &judge, "eval-dismiss").unwrap();
    let id = shown(root)["promise_findings"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    for (key, reason) in [
        ("dismiss-1", "Not a promise."),
        ("dismiss-2", "Still not a promise."),
    ] {
        apply(
            root,
            key,
            "worker-b",
            json!({
                "operation":"dismiss_promise_finding",
                "thread":thread,
                "finding":id,
                "reason":reason
            }),
        );
    }
    let db = Connection::open(root.join("journal.sqlite3")).unwrap();
    let rows: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM workspace_promise_finding_dispositions",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(rows, 2);
    drop(db);
    let second = Fake::new(&[("I will fix it.", Classification::Promise, 0.9)]);
    screen(root, &second, "eval-dismiss-new").unwrap();
    assert!(second.calls.borrow().is_empty());
    assert!(
        shown(root)["promise_findings"]
            .as_array()
            .unwrap()
            .iter()
            .all(|f| f["status"] != "open")
    );
}

#[test]
fn an_unreadable_conversation_archive_is_unknown_and_keeps_the_cursor() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    register(root, "worker-a");
    let _thread = main_thread(root, "req", "Fix it.");
    std::fs::write(root.join("conversations.sqlite3"), b"not a database").unwrap();
    let judge = Fake::new(&[]);
    assert!(screen(root, &judge, "eval-unreadable").is_err());
    let db = Connection::open(root.join("journal.sqlite3")).unwrap();
    let cursors: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM workspace_promise_screen_cursors",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(cursors, 0);
}

#[test]
fn concurrent_screens_do_not_duplicate_judge_calls_or_cursor_advance_past_work() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;
    struct Slow {
        calls: AtomicUsize,
    }
    impl Judge for Slow {
        fn assess(&self, _: &str) -> super::Result<Assessment> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(20));
            Ok(Assessment {
                classification: Classification::Promise,
                probability: 0.9,
            })
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    register(root, "worker-a");
    let thread = main_thread(root, "req", "Fix both.");
    comment(root, "says-a", "worker-a", &thread, "I will fix A.");
    comment(root, "says-b", "worker-a", &thread, "I will fix B.");
    let judge = Slow {
        calls: AtomicUsize::new(0),
    };
    std::thread::scope(|scope| {
        let first =
            scope.spawn(|| screen(root, &judge, "eval-concurrent").map_err(|e| e.to_string()));
        let second =
            scope.spawn(|| screen(root, &judge, "eval-concurrent").map_err(|e| e.to_string()));
        first.join().unwrap().unwrap();
        second.join().unwrap().unwrap();
    });
    assert_eq!(judge.calls.load(Ordering::SeqCst), 2);
    assert_eq!(
        shown(root)["promise_findings"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| f["status"] == "open")
            .count(),
        2
    );
}

#[test]
fn a_permanently_failing_candidate_is_marked_error_and_advances_screening() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    register(root, "worker-a");
    let thread = main_thread(root, "req", "Fix both.");
    comment(root, "says-a", "worker-a", &thread, "I will fail.");
    comment(root, "says-b", "worker-a", &thread, "I will succeed.");
    struct FailsA {
        calls: RefCell<Vec<String>>,
    }
    impl Judge for FailsA {
        fn assess(&self, text: &str) -> super::Result<Assessment> {
            self.calls.borrow_mut().push(text.to_owned());
            if text == "I will fail." {
                return Err("judge unavailable".into());
            }
            Ok(Assessment {
                classification: Classification::Promise,
                probability: 0.9,
            })
        }
    }
    let judge = FailsA {
        calls: RefCell::new(Vec::new()),
    };
    for _ in 0..3 {
        assert!(screen(root, &judge, "eval-stuck").is_err());
    }
    assert_eq!(
        judge
            .calls
            .borrow()
            .iter()
            .filter(|text| text.as_str() == "I will fail.")
            .count(),
        3
    );
    assert_eq!(
        judge
            .calls
            .borrow()
            .iter()
            .filter(|text| text.as_str() == "I will succeed.")
            .count(),
        1
    );
    let view = shown(root);
    let findings = view["promise_findings"].as_array().unwrap();
    assert!(
        findings
            .iter()
            .any(|f| f["utterance_text"] == "I will fail." && f["status"] == "error")
    );
    assert!(
        findings
            .iter()
            .any(|f| f["utterance_text"] == "I will succeed." && f["status"] == "open")
    );
    let db = Connection::open(root.join("journal.sqlite3")).unwrap();
    let pending: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM workspace_promise_screenings WHERE status='pending'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(pending, 0);
    let cursor: i64 = db
        .query_row(
            "SELECT COALESCE(MAX(after_sequence),0) FROM workspace_promise_screen_cursors",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(cursor > 0);
    drop(db);
    comment(root, "says-c", "worker-a", &thread, "I will continue.");
    let judge = Fake::new(&[("I will continue.", Classification::Promise, 0.9)]);
    screen(root, &judge, "eval-stuck").unwrap();
    assert_eq!(
        judge.calls.borrow().as_slice(),
        ["I will continue.".to_owned()]
    );
}
