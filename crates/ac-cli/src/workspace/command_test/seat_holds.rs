use super::Workspace;
use crate::overlord::Overlord;
use serde_json::json;
use std::process::Command;

fn blocked(w: &Workspace, task: &str) -> serde_json::Value {
    let home = w.show()["home"].clone();
    let rows = home["blocked"].as_array().unwrap();
    rows.iter()
        .find(|row| row["task"] == task)
        .cloned()
        .unwrap_or_default()
}

fn look(w: &Workspace) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "look"])
        .arg(&w.endpoint)
        .arg(w.credential("commander"))
        .output()
        .unwrap();
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn home_and_look_explain_a_lost_worker_a_wait_and_frozen_checks() {
    let mut w = Workspace::new();
    w.stop();
    let stand = Overlord::start(
        &w,
        vec![crate::overlord::pane(
            "%1",
            "codex",
            "fixture-worker-a",
            "working",
            json!({}),
        )],
    );
    w.start();
    w.open();
    let task = "ws-request-task";
    let take = w.apply(
        "pick",
        "worker-a",
        json!({"operation":"take","task":task,"expected":w.basis()}),
    );
    assert!(blocked(&w, task).is_null(), "moving work is not blocked");
    stand.set(vec![]);
    w.apply(
        "progress",
        "commander",
        json!({"operation":"comment","thread":task,"body":"How far is it?"}),
    );
    crate::overlord::until("the closed pane", || {
        let seen = w.show()["delivery"]["receivers"].to_string();
        seen.contains("unmatched").then_some(())
    });
    assert!(blocked(&w, task).is_null(), "a missing pane is no stop");
    w.read_message("worker-a", "progress", "How far is it?");
    w.apply("pause", "worker-a", json!({"operation":"wait","task":task,"expected":w.basis(),"sortie":take["result"]["key"],"reason":"Report summary differs","resume_when":"Waits on saved commit · main checks its result","uncertain":false,"commit":"a".repeat(40)}));
    let waiting = blocked(&w, task);
    assert_eq!(waiting["who"], "worker-a");
    assert_eq!(
        waiting["reason"],
        "Waits on saved commit · main checks its result"
    );
    assert_eq!(w.show()["waiting"][0]["why"], waiting["reason"]);
    w.apply("faults","worker-b",json!({"operation":"observe","valid_seconds":600,"readings":[
        {"subject":"red main","level":"attention","summary":"merges frozen"},
        {"subject":"Remote worker · peer","level":"attention","summary":"service PATH missing CLI · 403"}
    ]}));
    let attention = w.show()["home"]["stalled"]["attention"].to_string();
    assert!(
        attention.contains("red main · merges frozen"),
        "{attention}"
    );
    let lines = look(&w);
    for expected in [
        "ready 0 reported 0 waiting 1",
        "Waits on saved commit · main checks its result",
        "red main",
        "merges frozen",
        "PATH missing CLI · 403",
    ] {
        assert!(lines.contains(expected), "{expected} missing in {lines}");
    }
    assert!(!lines.contains("Report summary differs"), "{lines}");
}

#[test]
fn home_shows_queue_steps_and_reports_the_queue_refuses() {
    let row = |mode: &str| json!({"reference":"ac:queue","observation":mode});
    let publishing = json!({"publishing":true});
    let outside = "Not in the landing queue";
    let cases = [
        (
            json!([row("routine")]),
            &publishing,
            "queued",
            "Check publication",
        ),
        (
            json!([row("decision")]),
            &json!({"ready":true}),
            "queued",
            "Check final verification",
        ),
        (
            json!([row("routine")]),
            &json!({"blocked":"older hold"}),
            "queue_blocked",
            "older hold",
        ),
        (
            json!([row("routne")]),
            &publishing,
            "queue_blocked",
            "Not in the landing queue · the report has no valid queue request",
        ),
        (
            json!([row("routine"), row("routine")]),
            &publishing,
            "queue_blocked",
            outside,
        ),
        (
            json!([{"reference":"fixture","observation":"x"}]),
            &publishing,
            "queue_blocked",
            outside,
        ),
    ];
    let mut w = Workspace::new();
    w.open();
    w.apply(
        "wip",
        "commander",
        json!({"operation":"wip","limit":9,"reason":"One goal per case"}),
    );
    for (n, (evidence, ..)) in cases.iter().enumerate() {
        let task = format!("ws-case-{n}-task");
        w.apply(&format!("case-{n}"), "commander", json!({"operation":"open","title":"Queue","body":"Work","requirements":"Done","session":"worker-a","consumer":"commander"}));
        let take = w.apply(
            &format!("take-{n}"),
            "worker-a",
            json!({"operation":"take","task":task,"expected":w.basis_for(&task)}),
        );
        w.apply(&format!("deliver-{n}"), "worker-a", json!({"operation":"report","task":task,"expected":w.basis_for(&task),"sortie":take["result"]["key"],"summary":"Done","commit":"b".repeat(40),"evidence":evidence,"gate":{"status":"pass","observation":"cargo xtask verify passed"}}));
    }
    w.stop();
    std::fs::write(w.directory.path().join("builtin-landing"), "").unwrap();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute_batch("CREATE TABLE landing_progress(task TEXT PRIMARY KEY,report TEXT,status TEXT); CREATE TABLE landing_checks(report TEXT PRIMARY KEY,snapshot TEXT);
        INSERT INTO landing_progress SELECT id,json_extract(document,'$.latest_report'),'active' FROM tasks WHERE json_extract(document,'$.latest_report') IS NOT NULL;").unwrap();
    for (n, (_, snapshot, ..)) in cases.iter().enumerate() {
        let task = format!("ws-case-{n}-task");
        db.execute(
            "INSERT INTO landing_checks SELECT report,?1 FROM landing_progress WHERE task=?2",
            [snapshot.to_string(), task],
        )
        .unwrap();
    }
    w.start();
    let view = w.show();
    let find = |rows: &serde_json::Value, task: &str| {
        let mut rows = rows.as_array().unwrap().iter();
        rows.find(|row| row["task"] == task).unwrap().clone()
    };
    for (n, (_, _, state, reason)) in cases.iter().enumerate() {
        let task = format!("ws-case-{n}-task");
        let shown = find(&view["home"]["blocked"], &task);
        assert_eq!(shown["state"], *state, "{shown}");
        assert!(
            shown["reason"].as_str().unwrap().contains(reason),
            "{shown}"
        );
        assert_eq!(find(&view["waiting"], &task)["standing"], shown["reason"]);
    }
    w.stop();
}

#[test]
fn home_and_look_count_conversations_beyond_twelve() {
    let mut w = Workspace::new();
    for i in 0..13 {
        w.apply(
            &format!("thread-{i}"),
            "commander",
            json!({"operation":"discuss","target":{"kind":"main"},"body":format!("Unworked commander request {i}"),"session":null}),
        );
        let home = w.show()["home"].clone();
        let shown = home["requests"].as_array().unwrap().len();
        assert_eq!(
            (shown, &home["requests_more"]),
            ((i + 1).min(12), &json!(i / 12))
        );
    }
    assert!(look(&w).contains("requests more 1"));
    w.stop();
}

#[path = "stopped_work.rs"]
mod stopped_work;
