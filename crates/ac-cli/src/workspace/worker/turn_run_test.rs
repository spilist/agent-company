use super::*;
use std::{
    os::unix::process::CommandExt,
    process::{Command, Stdio},
    time::Duration,
};

#[test]
fn fail_turn_clears_ownership_fields_and_terminates_its_launch() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("worker-turns")).unwrap();
    let key = dir.path().join("starter.key");
    fs::write(&key, "starter:secret").unwrap();
    let ctx = turn::Ctx {
        store: dir.path(),
        endpoint: "http://127.0.0.1:1/agent-company",
        key: &key,
        admin: dir.path().join("administration.key"),
        acting: "starter",
        name: "w-fail",
    };
    let mut command = Command::new("/bin/sleep");
    command
        .arg("10")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command.process_group(0);
    let child = command.spawn().unwrap();
    let pid = child.id();
    let mut launch = turn_exec::Launch {
        child,
        pid,
        start: turn_exec::process_start(pid),
    };
    let mut record = json!({
        "name":"w-fail","task":"t","status":"running",
        "pid":pid,"start_ticks":"tick","owner_pid":1234,"owner_start":"owner-tick",
        "error":null,
    });
    fail_turn(
        &ctx,
        &mut record,
        "collect failed".into(),
        Some(&mut launch),
    );
    let saved: Value =
        serde_json::from_slice(&fs::read(dir.path().join("worker-turns/w-fail.json")).unwrap())
            .unwrap();
    assert_eq!(saved["status"], "failed");
    assert_eq!(saved["error"], "collect failed");
    assert!(saved["pid"].is_null() && saved["start_ticks"].is_null());
    assert!(saved["owner_pid"].is_null() && saved["owner_start"].is_null());
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    while turn_exec::process_start(pid).is_some() && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        turn_exec::process_start(pid).is_none(),
        "launch child must be reaped"
    );
}
