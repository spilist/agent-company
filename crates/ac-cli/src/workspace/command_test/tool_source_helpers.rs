use super::*;
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    process::Command,
};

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
