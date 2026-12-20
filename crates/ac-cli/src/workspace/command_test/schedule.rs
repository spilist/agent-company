use super::Workspace;
use serde_json::Value;
use std::time::Duration;

fn sql(w: &Workspace, statement: &str) {
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute_batch(statement).unwrap();
}

fn count(w: &Workspace, statement: &str) -> i64 {
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.query_row(statement, [], |row| row.get(0)).unwrap()
}

fn wait_for(seconds: u64, mut ready: impl FnMut() -> bool) {
    let end = std::time::Instant::now() + Duration::from_secs(seconds);
    loop {
        if ready() {
            return;
        }
        assert!(std::time::Instant::now() < end);
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn schedule(w: &Workspace) -> Value {
    w.show()["schedules"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["device"] != "goal-premortem")
        .cloned()
        .unwrap_or(Value::Null)
}

fn register_past(w: &Workspace, device: &str) {
    sql(
        w,
        &format!(
            "INSERT INTO workspace_schedules(device,interval_seconds,next_due_at) VALUES ('{device}',60,unixepoch('now')-100)"
        ),
    );
}

#[test]
fn a_due_schedule_fires_once_and_restart_after_due_keeps_one_run() {
    let mut w = Workspace::new();
    register_past(&w, "retro");
    wait_for(10, || {
        count(
            &w,
            "SELECT COUNT(*) FROM workspace_schedule_runs WHERE device='retro' AND finished_at IS NOT NULL",
        ) == 1
    });
    assert_eq!(schedule(&w)["status"], "waiting");
    assert_eq!(schedule(&w)["last_result"], "ok");
    w.stop();
    w.start();
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(
        count(
            &w,
            "SELECT COUNT(*) FROM workspace_schedule_runs WHERE device='retro'"
        ),
        1
    );
}

#[test]
fn a_dangling_run_shows_uncertain_and_never_refires_after_restart() {
    let mut w = Workspace::new();
    register_past(&w, "watch-device");
    sql(
        &w,
        "INSERT INTO workspace_schedule_runs(device,due_at,started_at) VALUES ('watch-device',(SELECT next_due_at FROM workspace_schedules WHERE device='watch-device'),unixepoch('now'))",
    );
    w.stop();
    w.start();
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(schedule(&w)["status"], "uncertain");
    assert_eq!(
        count(
            &w,
            "SELECT COUNT(*) FROM workspace_schedule_runs WHERE device='watch-device'"
        ),
        1
    );
}

#[test]
fn duplicate_due_records_create_one_run_and_advance_past_the_due() {
    let w = Workspace::new();
    register_past(&w, "duty-device");
    sql(
        &w,
        "INSERT INTO workspace_schedule_runs(device,due_at,started_at,finished_at,result) VALUES ('duty-device',(SELECT next_due_at FROM workspace_schedules WHERE device='duty-device'),unixepoch('now')-100,unixepoch('now')-90,'ok')",
    );
    wait_for(10, || {
        count(
            &w,
            "SELECT COUNT(*) FROM workspace_schedule_runs WHERE device='duty-device'",
        ) == 1
            && schedule(&w)["status"] == "waiting"
            && count(
                &w,
                "SELECT COUNT(*) FROM workspace_schedules WHERE device='duty-device' AND next_due_at > unixepoch('now')",
            ) == 1
    });
    assert_eq!(
        count(
            &w,
            "SELECT COUNT(*) FROM workspace_schedule_runs WHERE device='duty-device' AND finished_at IS NOT NULL"
        ),
        1
    );
}

#[test]
fn an_unowned_follow_up_wakes_main_once_without_another_write() {
    use super::delivery::{Overlord, pane};
    use serde_json::json;
    let mut w = Workspace::new();
    let thread = super::conversation::start(&w);
    w.stop();
    let stand = Overlord::start(&w, vec![]);
    w.start();
    let deadline = "2099-01-01T00:00:00Z";
    let reply = [
        "reply",
        "--promise",
        &thread,
        "intent",
        deadline,
        "Follow up",
    ];
    for id in ["due", "settled", "bound"] {
        crate::success(
            std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
                .arg("workspace")
                .args(reply)
                .env("AC_WORKSPACE_ENDPOINT", &w.endpoint)
                .env("AC_SESSION_CREDENTIAL", w.credential("worker-a"))
                .env("AC_REPLY_KEY", id)
                .output()
                .unwrap(),
        );
    }
    // Advance all deadlines together, then leave the controller alone.
    sql(
        &w,
        "UPDATE workspace_promises SET deadline=strftime('%Y-%m-%dT%H:%M:%SZ','now','+1 seconds')",
    );
    let notices = "SELECT count(*) FROM workspace_comments WHERE actor='controller' AND id GLOB 'promise-due-*'";
    wait_for(12, || count(&w, notices) == 3);
    w.apply("done","worker-a",json!({"operation":"resolve_promise","thread":thread,"promise":"settled","evidence":null,"reason":"No longer needed"}));
    w.apply(
        "bind-check",
        "worker-a",
        json!({
            "operation":"rebind_promise","thread":thread,"promise":"bound",
            "outcome_kind":"task","outcome_reference":"pending","outcome_phase":"accepted"
        }),
    );
    w.stop();
    let main = pane("%1", "codex", "fixture-worker-a", "idle", json!({}));
    stand.set(vec![main]);
    w.start();
    let typed = || {
        stand
            .posts(200)
            .into_iter()
            .map(|p| p["text"].as_str().unwrap().to_owned())
            .collect::<String>()
    };
    wait_for(15, || typed().contains("Promise due is overdue"));
    w.stop();
    w.start();
    std::thread::sleep(Duration::from_secs(2));
    let output = typed();
    assert!(!output.contains("Promise settled is overdue"));
    assert!(!output.contains("Promise bound is overdue"));
    assert_eq!(output.matches("Promise due is overdue").count(), 1);
    assert_eq!(count(&w, notices), 3);
}

#[path = "terminal_reach_test.rs"]
mod terminal_reach_test;
