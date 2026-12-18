use super::{Workspace, import_records};
use serde_json::{Value, json};
use std::{
    fs,
    time::{Duration, Instant},
};

#[test]
fn two_reports_merge_concurrently_and_install_serially() {
    let mut w = Workspace::new();
    w.open();
    let records = [
        json!({"type":"session_meta","payload":{"id":"parallel-source"}}),
        json!({"type":"response_item","timestamp":"2026-12-05T00:00:00Z","payload":{"type":"message","role":"user","id":"parallel-event","content":[{"type":"input_text","text":"Be main"}]}}),
    ];
    let snapshot = import_records(
        &w,
        &w.directory.path().join("parallel-source.jsonl"),
        &records,
    );
    let source = json!({"session":"parallel-source","event":"parallel-event","snapshot":snapshot});
    w.apply("parallel-commission", "commander", json!({"operation":"commission","role":"main","sessions":["worker-b"],"scope":{"kind":"company"},"capabilities":["manage"],"source":source,"reason":"Fixture main"}));
    w.apply("parallel-bind", "worker-b", json!({"operation":"bind","commission":"parallel-commission","generation":0,"session":"worker-b","reason":"Fixture","evidence":[{"reference":"fixture","observation":"Main is registered."}]}));
    let log = w.directory.path().join("parallel-log");
    let gate = w.directory.path().join("install-gate");
    // The supervisor steps one report after the other and waits on a gated install. Both reports
    // are recorded before its first pass, so neither starts behind the other's install.
    super::landing::take(&w, "parallel-pickup");
    w.apply("parallel-report", "worker-a", json!({"operation":"report","task":"ws-request-task","expected":w.basis(),"sortie":"ws-parallel-pickup","summary":"Done","commit":"1".repeat(40),"evidence":[{"reference":"fixture","observation":"Done"}]}));
    super::landing::take_next(&w, "parallel-pickup2");
    w.apply("parallel-report2", "worker-a", json!({"operation":"report","task":"ws-next-task","expected":w.basis_for("ws-next-task"),"sortie":"ws-parallel-pickup2","summary":"Done","commit":"1".repeat(40),"evidence":[{"reference":"fixture","observation":"Done"}]}));
    super::landing::enable_provider(&mut w, "case-parallel");
    let until = Instant::now() + Duration::from_secs(30);
    loop {
        let lines = fs::read_to_string(&log).unwrap_or_default();
        let merged = lines.matches("merge ").count();
        if merged == 2 {
            break;
        }
        assert!(
            Instant::now() < until,
            "both reports must merge while installs wait"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    fs::write(&gate, "").unwrap();
    let done = Instant::now() + Duration::from_secs(30);
    loop {
        let installed = ["ws-request-task", "ws-next-task"].iter().all(|task| {
            fs::read(w.directory.path().join(task))
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                .is_some_and(|v| v["installed_commit"] == "3".repeat(40))
        });
        if installed {
            break;
        }
        assert!(
            Instant::now() < done,
            "both reports must install after the gate"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    let lines = fs::read_to_string(&log).unwrap();
    let order: Vec<_> = lines.lines().collect();
    let first_install = order
        .iter()
        .position(|l| l.starts_with("install "))
        .unwrap();
    let merges_before = order[..first_install]
        .iter()
        .filter(|l| l.starts_with("merge "))
        .count();
    assert_eq!(
        merges_before, 2,
        "both merges precede any install: {order:?}"
    );
}
