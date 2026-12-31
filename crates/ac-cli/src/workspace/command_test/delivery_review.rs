use super::*;
use super::delivery_relief::{receive, rotate_main, taken_by_b};
use rusqlite::params;

fn hex40(n: u8) -> String {
    format!("{n:040x}")
}

fn request_body(thread: &str, report: &str, base: &str, head: &str, pull: u64) -> String {
    let observation = format!(
        "Reviewed head: {head}, Base: {base}, review SHA256 {}, discussion SHA256 {}",
        "a".repeat(64),
        "b".repeat(64)
    );
    let evidence = json!({
        "reference": format!("https://github.com/spilist/agent-company/pull/{pull}#issuecomment-1"),
        "observation": observation
    });
    format!(
        "Main review required for {thread} report {report}. Read the review and replies, then record pass/blocker/unknown per docs/Landing.md for {evidence}"
    )
}

fn install_bindings(w: &Workspace) {
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute_batch("CREATE TABLE IF NOT EXISTS landing_publication_bindings(report TEXT NOT NULL, base TEXT NOT NULL, head TEXT NOT NULL, confirmed INTEGER NOT NULL DEFAULT 0, sequence INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(report,base)) STRICT;").unwrap();
}

fn add_binding(w: &Workspace, report: &str, base: &str, head: &str, sequence: i64) {
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "INSERT INTO landing_publication_bindings(report,base,head,confirmed,sequence) VALUES(?1,?2,?3,1,?4)",
        params![report, base, head, sequence],
    )
    .unwrap();
}

fn add_notice(w: &Workspace, id: &str, thread: &str, body: &str) {
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let at = "2026-12-31T00:00:00.000Z";
    let source = json!({
        "id": id,
        "timestamp": at,
        "kind": "report_notice",
        "role": "assistant",
        "origin": "ac.workspace",
        "content": [{"type":"text","text":body}],
        "record": {
            "provider": "ac.workspace",
            "actor": "controller",
            "parent": thread,
            "body": body,
            "main": false,
            "main_route": true
        }
    })
    .to_string();
    db.execute(
        "INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest) VALUES(?1,?2,'controller',?3,?4,?5,?6)",
        params![id, thread, body, at, source, format!("digest-{id}")],
    )
    .unwrap();
}

fn pending_ids(w: &Workspace, session: &str, thread: &str) -> Vec<String> {
    let view = w.show();
    view["delivery"]["pending"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["session"] == session && p["thread"] == thread)
        .map(|p| {
            p["messages"]
                .as_array()
                .unwrap()
                .iter()
                .map(|m| m["id"].as_str().unwrap().to_owned())
                .collect()
        })
        .unwrap_or_default()
}

fn main_attempt_ids(w: &Workspace, session: &str) -> Vec<String> {
    w.show()["delivery"]["attempts"]
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .find(|a| a["session"] == session)
        .and_then(|a| a["messages"].as_array())
        .map(|ms| {
            ms.iter()
                .map(|m| m["id"].as_str().unwrap().to_owned())
                .collect()
        })
        .unwrap_or_default()
}

fn report_task(w: &Workspace, thread: &str, sortie: &Value) {
    w.apply(
        "report-b",
        "worker-b",
        json!({"operation":"report","task":thread,"expected":w.basis(),"sortie":sortie,
            "summary":"Reported for delivery.","commit":"a".repeat(40),
            "gate":{"status":"pass","observation":"Verified"},
            "evidence":[{"reference":"fixture","observation":"Checked."}]}),
    );
}

#[test]
fn a_superseded_review_request_keeps_its_report_notice_and_drops_at_claim() {
    let (w, stand, thread, sortie) = taken_by_b();
    report_task(&w, &thread, &sortie);
    install_bindings(&w);
    let (base_a, head_a) = (hex40(1), hex40(2));
    add_binding(&w, "ws-report-bundle", &base_a, &head_a, 1);
    add_notice(
        &w,
        "review-needed-old",
        &thread,
        &request_body(&thread, "ws-report-bundle", &base_a, &head_a, 1443),
    );
    let busy = || vec![pane("%1", "claude", "fixture-c", "working", json!({}))];
    stand.set(busy());
    until("both messages are selected for main", || {
        let ids = pending_ids(&w, "worker-c", &thread);
        (ids.iter().any(|id| id == "report-b") && ids.iter().any(|id| id == "review-needed-old"))
            .then_some(())
    });
    assert!(stand.posts(200).len() == 1, "only the worker opening was typed");
    let (base_b, head_b) = (hex40(3), hex40(4));
    add_binding(&w, "ws-report-bundle", &base_b, &head_b, 2);
    until("the source stamp drops the old request while the server runs", || {
        let ids = pending_ids(&w, "worker-c", &thread);
        (ids.iter().any(|id| id == "report-b")
            && ids.iter().all(|id| id != "review-needed-old")
            && ids.len() == 1)
            .then_some(())
    });
    assert!(stand.posts(200).len() == 1, "no claim happened while main was busy");
    stand.set(vec![pane("%1", "claude", "fixture-c", "idle", json!({}))]);
    let index = stand.posts(200).len();
    let typed = receive(&w, &stand, index, "fixture-c");
    let text = typed["text"].as_str().unwrap();
    assert!(text.contains("Report task:"), "{text}");
    assert!(!text.contains("Main review required"), "{text}");
    assert_eq!(main_attempt_ids(&w, "worker-c"), vec!["report-b"]);
    assert_eq!(stand.posts(200).len(), 2, "one main delivery call");

    // A new request for the current integration survives main rotation and reaches the successor.
    stand.set(vec![]);
    add_notice(
        &w,
        "review-needed-new",
        &thread,
        &request_body(&thread, "ws-report-bundle", &base_b, &head_b, 1445),
    );
    rotate_main(&w);
    until("the successor gets only the current request", || {
        let ids = pending_ids(&w, "worker-e", &thread);
        (ids == vec!["review-needed-new".to_owned()]).then_some(())
    });
    stand.set(vec![pane("%1", "claude", "fixture-e", "idle", json!({}))]);
    let index = stand.posts(200).len();
    let typed = receive(&w, &stand, index, "fixture-e");
    let text = typed["text"].as_str().unwrap();
    assert!(text.contains("review-needed-new") && text.contains(&head_b), "{text}");
    assert!(!text.contains(&head_a) && !text.contains("review-needed-old"), "{text}");
    assert_eq!(main_attempt_ids(&w, "worker-e"), vec!["review-needed-new"]);
}

#[test]
fn without_an_integration_change_the_same_bundle_types_both_messages() {
    let (w, stand, thread, sortie) = taken_by_b();
    report_task(&w, &thread, &sortie);
    install_bindings(&w);
    let (base_a, head_a) = (hex40(1), hex40(2));
    add_binding(&w, "ws-report-bundle", &base_a, &head_a, 1);
    add_notice(
        &w,
        "review-needed-old",
        &thread,
        &request_body(&thread, "ws-report-bundle", &base_a, &head_a, 1443),
    );
    stand.set(vec![pane("%1", "claude", "fixture-c", "working", json!({}))]);
    until("the control bundle waits for main", || {
        let ids = pending_ids(&w, "worker-c", &thread);
        (ids.len() == 2
            && ids.iter().any(|id| id == "report-b")
            && ids.iter().any(|id| id == "review-needed-old"))
            .then_some(())
    });
    stand.set(vec![pane("%1", "claude", "fixture-c", "idle", json!({}))]);
    let index = stand.posts(200).len();
    let typed = receive(&w, &stand, index, "fixture-c");
    let text = typed["text"].as_str().unwrap();
    assert!(text.contains("Report task:") && text.contains("Main review required"), "{text}");
    assert_eq!(
        main_attempt_ids(&w, "worker-c"),
        vec!["report-b", "review-needed-old"]
    );
    assert_eq!(stand.posts(200).len(), 2, "one main delivery call for both");
}

#[test]
fn a_stale_request_alone_makes_no_delivery_call_after_the_binding_moves() {
    let (w, stand, thread, _) = taken_by_b();
    install_bindings(&w);
    let (base_a, head_a) = (hex40(1), hex40(2));
    add_binding(&w, "ws-report-bundle", &base_a, &head_a, 1);
    add_notice(
        &w,
        "review-needed-old",
        &thread,
        &request_body(&thread, "ws-report-bundle", &base_a, &head_a, 1443),
    );
    stand.set(vec![pane("%1", "claude", "fixture-c", "working", json!({}))]);
    until("the stale request waits for main", || {
        pending_ids(&w, "worker-c", &thread)
            .iter()
            .any(|id| id == "review-needed-old")
            .then_some(())
    });
    let (base_b, head_b) = (hex40(3), hex40(4));
    add_binding(&w, "ws-report-bundle", &base_b, &head_b, 2);
    until("the stale request disappears", || {
        pending_ids(&w, "worker-c", &thread).is_empty().then_some(())
    });
    stand.set(vec![pane("%1", "claude", "fixture-c", "idle", json!({}))]);
    let before = stand.posts(200).len();
    std::thread::sleep(Duration::from_millis(2500));
    assert_eq!(stand.posts(200).len(), before, "no delivery call for the retired request");
}
