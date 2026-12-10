use super::*;
use sha2::{Digest, Sha256};
use std::{
    io::Write,
    path::{Path, PathBuf},
    process::Command,
};

pub(super) fn append_tool(path: &Path, tool: &Value) {
    writeln!(
        std::fs::OpenOptions::new().append(true).open(path).unwrap(),
        "{tool}"
    )
    .unwrap();
}

pub(super) fn read_sources(w: &Workspace, http: &ureq::Agent, key: &str, task: &str) -> Value {
    let mut response = http
        .get(format!("{}/api/task-sources/{task}?offset=0", w.endpoint))
        .header("authorization", format!("Bearer {}", key.trim()))
        .call()
        .unwrap();
    assert!(response.status().is_success());
    response.body_mut().read_json().unwrap()
}

#[path = "tool_source_unknown_test.rs"]
mod tool_source_unknown_test;

pub(super) fn transcript_fixture() -> (Workspace, PathBuf) {
    let mut w = Workspace::new();
    w.stop();
    let projects = w.directory.path().join("provider/projects/fixture");
    std::fs::create_dir_all(&projects).unwrap();
    (w, projects.join("fixture-worker-b.jsonl"))
}

pub(super) fn enroll(w: &Workspace, request: &str, session: &str, engine: &str) {
    w.apply(request, "commander", json!({"operation":"register","session":session,"engine":engine,"provider_session":format!("fixture-{session}"),"label":session}));
    assert!(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "key"])
            .arg(&w.store)
            .arg(session)
            .output()
            .unwrap()
            .status
            .success()
    );
}

pub(super) fn bind_main(w: &Workspace, request: &str) {
    start(w);
    w.apply(request, "worker-b", binding(1, "worker-b"));
}

pub(super) fn http() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into()
}

pub(super) fn observe(
    w: &Workspace,
    http: &ureq::Agent,
    key: &str,
    tool: &str,
    transcript: &Path,
    command: &str,
) -> Value {
    let mut response = http.post(format!("{}/api/tool-observations", w.endpoint))
        .header("authorization", format!("Bearer {}", key.trim()))
        .send_json(json!({"session":"fixture-worker-b","tool":tool,"transcript":transcript,"command_digest":Sha256::digest(command.as_bytes()).iter().map(|b|format!("{b:02x}")).collect::<String>()})).unwrap();
    assert!(response.status().is_success());
    response.body_mut().read_json().unwrap()
}

pub(super) fn claim_text(
    w: &Workspace,
    http: &ureq::Agent,
    key: &str,
    session: &str,
    matches: impl Fn(&str) -> bool,
) -> bool {
    for _ in 0..3 {
        let mut response = http
            .post(format!("{}/api/hook-claims", w.endpoint))
            .header("authorization", format!("Bearer {}", key.trim()))
            .send_json(json!({"session":session}))
            .unwrap();
        let value: Value = response.body_mut().read_json().unwrap();
        if value["text"].as_str().is_some_and(&matches) {
            return true;
        }
    }
    false
}

pub(super) fn read_followup(w: &Workspace, task: &str, actor: &str, entry: &Value) -> Value {
    followup(w, task, actor, entry, false)
}

pub(super) fn ack_followup(w: &Workspace, task: &str, actor: &str, entry: &Value) -> Value {
    followup(w, task, actor, entry, true)
}

fn followup(w: &Workspace, task: &str, actor: &str, entry: &Value, ack: bool) -> Value {
    let id = entry["id"].as_str().unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
    command
        .args(["workspace", "task-followup", &w.endpoint])
        .arg(w.credential(actor))
        .args([task, id]);
    if ack {
        command.args([
            entry["head"].as_str().unwrap_or("-"),
            entry["digest"].as_str().unwrap(),
        ]);
    }
    crate::success(command.output().unwrap())
}

#[test]
fn overflow_and_compacted_notices_require_explicit_acknowledgment() {
    let w = Workspace::new();
    w.open();
    let task = "ws-request-task";
    let route = thread(&w, task);
    w.apply("notice-assign", "commander", json!({"operation":"assign","thread":task,"session":"worker-b","generation":route["generation"],"expected":route["basis"]["task"]["expected"],"reason":"Fixture assignment"}));
    let expected = thread(&w, task)["basis"]["task"]["expected"].clone();
    let sortie = w.apply(
        "notice-take",
        "worker-b",
        json!({"operation":"take","task":task,"expected":expected}),
    )["result"]["key"]
        .clone();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute("INSERT INTO workspace_tool_claims(task,invocation_token,actor,provider_session,tool_id,transcript,command_digest,request_digest,state) VALUES(?1,'token','main','provider','tool','/unknown','command','request','unknown')", [task]).unwrap();
    db.execute("INSERT INTO workspace_terminal_followup_overflow(provider_session,generation) VALUES('*',1)", []).unwrap();
    db.execute("INSERT INTO workspace_terminal_followup_compacted(task,count,last_id) VALUES(?1,1,'prior')", [task]).unwrap();
    drop(db);
    let report = || json!({"operation":"report","task":task,"sortie":sortie,"expected":thread(&w,task)["basis"]["task"]["expected"],"summary":"History and later coverage are unknown.","evidence":[{"reference":"test","observation":"Notices read"}]});
    w.reject("notice-before", "worker-b", report());
    let http = http();
    let key = std::fs::read_to_string(w.credential("worker-b")).unwrap();
    assert!(claim_text(&w, &http, &key, "fixture-worker-b", |text| text
        .contains("compacted")
        && text.contains("task-followup")));
    w.reject("notice-after-handoff", "worker-b", report());
    let compacted = read_followup(&w, task, "worker-b", &json!({"id":"compacted"}));
    assert_eq!(compacted["state"], "unknown");
    ack_followup(&w, task, "worker-b", &compacted);
    w.reject("notice-overflow-remains", "worker-b", report());
    assert!(claim_text(&w, &http, &key, "fixture-worker-b", |text| text
        .contains("full")
        && text.contains("task-followup")));
    w.reject("notice-overflow-handoff", "worker-b", report());
    let overflow = read_followup(&w, task, "worker-b", &json!({"id":"overflow"}));
    assert_eq!(overflow["state"], "unknown");
    ack_followup(&w, task, "worker-b", &overflow);
    w.apply("notice-after-ack", "worker-b", report());
}
