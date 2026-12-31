use super::delivery_relief::{receive, rotate_main, taken_by_b};
use super::*;
use ac_threads::threads::{messages, types::Request};
use rusqlite::params;

const REPORT: &str = "ws-report-b";

fn hex40(n: u8) -> String {
    format!("{n:040x}")
}

fn add_review(w: &Workspace, thread: &str, base: &str, head: &str, pull: u64) -> String {
    let observation = format!(
        "Reviewed head: {head}, Base: {base}, review SHA256 {}, discussion SHA256 {}",
        "a".repeat(64),
        "b".repeat(64)
    );
    let evidence = json!({
        "reference": format!("https://github.com/spilist/agent-company/pull/{pull}#issuecomment-1"),
        "observation": observation
    });
    let body = format!(
        "Main review required for {thread} report {REPORT}. Read the review and replies, then record pass/blocker/unknown per docs/Landing.md for {evidence}"
    );
    let id = format!(
        "review-needed-{}",
        ac_agents::storage::digest(body.as_bytes())
    );
    let request = Request::comment(id.clone(), "controller", thread, &body);
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let at = ac_journal::journal::store::now(&db).unwrap();
    messages::append_notice(&db, &request, thread, &body, "report_notice", &at).unwrap();
    id
}

fn add_binding(w: &Workspace, base: &str, head: &str, sequence: i64) {
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "INSERT INTO landing_publication_bindings(report,base,head,confirmed,sequence,attempt)
         VALUES(?1,?2,?3,1,?4,?4)",
        params![REPORT, base, head, sequence],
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
    let receipt = w.apply(
        "report-b",
        "worker-b",
        json!({"operation":"report","task":thread,"expected":w.basis(),"sortie":sortie,
            "summary":"Reported for delivery.","commit":"a".repeat(40),
            "gate":{"status":"pass","observation":"Verified"},
            "evidence":[{"reference":"fixture","observation":"Checked."}]}),
    );
    assert_eq!(receipt["result"]["key"], REPORT);
    sql(
        w,
        "CREATE TABLE IF NOT EXISTS landing_publication_bindings(
            report TEXT NOT NULL, base TEXT NOT NULL, head TEXT NOT NULL,
            confirmed INTEGER NOT NULL DEFAULT 0, sequence INTEGER NOT NULL DEFAULT 0,
            attempt INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(report,base)
         ) STRICT;",
    );
    add_binding(w, &hex40(1), &hex40(2), 1);
}

fn main_pane(state: &str) -> Vec<Value> {
    vec![pane("%1", "claude", "fixture-c", state, json!({}))]
}

fn pending_review(w: &Workspace, stand: &Overlord, thread: &str, report_pending: bool) -> String {
    stand.set(main_pane("working"));
    let old = add_review(w, thread, &hex40(1), &hex40(2), 1443);
    until("main has the original review request", || {
        let ids = pending_ids(w, "worker-c", thread);
        (ids.contains(&old)
            && ids.iter().any(|id| id == "report-b") == report_pending
            && ids.len() == 1 + usize::from(report_pending))
        .then_some(())
    });
    wait_receiver(w, "worker-c", "busy", None);
    old
}

fn supersede_during_host_lookup(w: &Workspace, stand: &Overlord) {
    let (listener, base, peer) = Overlord::unreachable(vec![]);
    listener.set_nonblocking(true).unwrap();
    stand.set_peers(vec![json!({"name":"peer","url":base})]);
    let next_lookup = || {
        let (socket, _) = until("the delivery scan reaches the peer", || {
            listener.accept().ok()
        });
        socket.set_nonblocking(false).unwrap();
        socket
    };
    let busy = next_lookup();
    stand.set(main_pane("idle"));
    peer.answer(busy);
    let idle = next_lookup();
    stand.set(main_pane("working"));
    stand.set_peers(vec![]);
    add_binding(w, &hex40(3), &hex40(4), 2);
    peer.answer(idle);
}

fn assert_retired(w: &Workspace, thread: &str, old: &str) {
    assert!(pending_ids(w, "worker-c", thread).is_empty());
    let view = w.show();
    let comment = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == old)
        .unwrap();
    assert_eq!(comment["acknowledged_by"], json!([]));
    assert_eq!(main_attempt_ids(w, "worker-c"), ["report-b"]);
}

#[test]
fn a_superseded_review_request_keeps_its_report_notice_and_drops_at_claim() {
    let (w, stand, thread, sortie) = taken_by_b();
    report_task(&w, &thread, &sortie);
    let old = pending_review(&w, &stand, &thread, true);
    assert_eq!(
        stand.posts(200).len(),
        1,
        "only the worker opening was typed"
    );
    supersede_during_host_lookup(&w, &stand);
    let typed = receive(&w, &stand, 1, "fixture-c");
    let text = typed["text"].as_str().unwrap();
    assert!(
        text.contains("Report task:") && text.contains(REPORT),
        "{text}"
    );
    assert!(
        !text.contains("Main review required") && !text.contains(&old),
        "{text}"
    );
    assert_retired(&w, &thread, &old);
    assert_eq!(stand.posts(200).len(), 2, "one main delivery call");

    stand.set(vec![]);
    let new = add_review(&w, &thread, &hex40(3), &hex40(4), 1445);
    rotate_main(&w);
    until("the successor gets only the current request", || {
        (pending_ids(&w, "worker-e", &thread) == [new.as_str()]).then_some(())
    });
    stand.set(vec![pane("%1", "claude", "fixture-e", "idle", json!({}))]);
    let typed = receive(&w, &stand, 2, "fixture-e");
    let text = typed["text"].as_str().unwrap();
    assert!(text.contains(&new) && text.contains(&hex40(4)), "{text}");
    assert!(!text.contains(&hex40(2)) && !text.contains(&old), "{text}");
    assert_eq!(main_attempt_ids(&w, "worker-e"), [new]);
}

#[test]
fn without_an_integration_change_the_same_bundle_types_both_messages() {
    let (w, stand, thread, sortie) = taken_by_b();
    report_task(&w, &thread, &sortie);
    let request = pending_review(&w, &stand, &thread, true);
    stand.set(main_pane("idle"));
    let typed = receive(&w, &stand, 1, "fixture-c");
    let text = typed["text"].as_str().unwrap();
    assert!(
        text.contains("Report task:") && text.contains("Main review required"),
        "{text}"
    );
    assert!(
        text.contains(&request) && text.contains(&hex40(2)),
        "{text}"
    );
    assert_eq!(
        main_attempt_ids(&w, "worker-c"),
        ["report-b", request.as_str()]
    );
    assert_eq!(stand.posts(200).len(), 2, "one main delivery call for both");
}

#[test]
fn a_stale_request_alone_makes_no_delivery_call_after_the_binding_moves() {
    let (w, stand, thread, sortie) = taken_by_b();
    report_task(&w, &thread, &sortie);
    stand.set(main_pane("idle"));
    receive(&w, &stand, 1, "fixture-c");
    let old = pending_review(&w, &stand, &thread, false);
    let before = stand.posts(200).len();
    assert_eq!(before, 2, "only the worker opening and report were typed");
    supersede_during_host_lookup(&w, &stand);
    wait_receiver(&w, "worker-c", "ready", None);
    assert_retired(&w, &thread, &old);
    assert_eq!(
        stand.posts(200).len(),
        before,
        "no delivery call for the retired request"
    );
}
