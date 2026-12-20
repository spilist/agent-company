use super::*;

#[test]
fn a_clean_exit_after_acknowledging_resumes_on_clock_wake() {
    let f = setup_wake("STOP-ONCE then report.");
    let first = command(&f, &[]).output().unwrap();
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    let between: Value = serde_json::from_slice(&first.stdout).unwrap();
    assert_eq!(
        (between["standing"].clone(), between["turn"].clone()),
        (json!("between"), json!(1))
    );
    f.w.apply(
        "correction",
        "commander",
        json!({"operation":"comment","thread":TASK,"body":"CORRECTION: STOP-ONCE resume me"}),
    );
    let stopped = command(&f, &[]).output().unwrap();
    assert!(stopped.status.success(), "{}", String::from_utf8_lossy(&stopped.stderr));
    let interrupted: Value = serde_json::from_slice(&stopped.stdout).unwrap();
    assert_eq!(interrupted["standing"], "interrupted");
    let record_path = f.w.store.join("worker-turns/w-turn.json");
    super::until("the clock wakes the interrupted turn to report", || {
        (report_summary(&f.w).contains("STOP-ONCE resume me") && !record_path.exists()).then_some(())
    });
    assert_zero_slot(&f);
    assert!(!f.w.credential("w-turn").exists());
    let view = f.w.show();
    let comment = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "correction")
        .unwrap();
    assert_eq!(comment["acknowledged_by"], json!(["w-turn"]));
    let argv: Vec<Value> = fs::read_to_string(f.w.store.join("turn-argv.txt"))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(argv.len(), 3, "{argv:?}");
    assert!(argv[2]
        .as_array()
        .unwrap()
        .iter()
        .any(|a| a == "--dangerously-bypass-approvals-and-sandbox"));
    assert!(argv[2].as_array().unwrap().iter().any(|a| a == "resume"));
    assert!(argv[2].as_array().unwrap().iter().any(|a| a == "thread-turn-1"));
    pids_dead(&f);
}

#[test]
fn an_acknowledged_correction_after_a_dead_turn_resumes_on_wake() {
    let f = setup("Dead acknowledged turn.");
    let first = command(&f, &[]).output().unwrap();
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    f.w.apply(
        "correction",
        "commander",
        json!({"operation":"comment","thread":TASK,"body":"CORRECTION: acknowledged before death"}),
    );
    let view = f.w.show();
    let digest = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "correction")
        .unwrap()["source"]["snapshot"]
        .as_str()
        .unwrap()
        .to_owned();
    f.w.apply(
        "ack-before-death",
        "w-turn",
        json!({"operation":"acknowledge","thread":TASK,"comment":"correction","digest":digest}),
    );
    let record_path = f.w.store.join("worker-turns/w-turn.json");
    let mut record: Value = serde_json::from_slice(&fs::read(&record_path).unwrap()).unwrap();
    let mut dead = std::process::Command::new("/bin/true").spawn().unwrap();
    let dead_pid = dead.id();
    dead.wait().unwrap();
    record["status"] = json!("running");
    record["pid"] = json!(dead_pid);
    record["start_ticks"] = Value::Null;
    record["owner_pid"] = Value::Null;
    record["owner_start"] = Value::Null;
    record["in_flight"] = json!([{"id":"correction","digest":digest}]);
    record["retries"] = json!(0);
    record["interrupted"] = json!(false);
    fs::write(&record_path, serde_json::to_string(&record).unwrap()).unwrap();
    let out = pass_command(&f).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let done: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        (done["standing"].clone(), done["turn"].clone()),
        (json!("released"), json!(2))
    );
    assert_zero_slot(&f);
    assert!(!record_path.exists());
    assert!(report_summary(&f.w).contains("acknowledged before death"));
    let view = f.w.show();
    let comment = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "correction")
        .unwrap();
    assert_eq!(comment["acknowledged_by"], json!(["w-turn"]));
    assert_eq!(pids(&f).len(), 2);
    pids_dead(&f);
}

#[test]
fn a_twice_interrupted_turn_surfaces_failed_and_does_not_respawn() {
    let f = setup("STOP-ALWAYS then stuck.");
    let first = command(&f, &[]).output().unwrap();
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    f.w.apply(
        "correction",
        "commander",
        json!({"operation":"comment","thread":TASK,"body":"CORRECTION: STOP-ALWAYS stuck"}),
    );
    let stopped = command(&f, &[]).output().unwrap();
    assert!(stopped.status.success(), "{}", String::from_utf8_lossy(&stopped.stderr));
    let interrupted: Value = serde_json::from_slice(&stopped.stdout).unwrap();
    assert_eq!(interrupted["standing"], "interrupted");
    let second = pass_command(&f).output().unwrap();
    assert!(!second.status.success());
    let failed: Value = serde_json::from_slice(&second.stdout).unwrap();
    assert_eq!(
        (failed["standing"].clone(), failed["act"].clone()),
        (json!("failed"), json!("look"))
    );
    let record_path = f.w.store.join("worker-turns/w-turn.json");
    let record: Value = serde_json::from_slice(&fs::read(&record_path).unwrap()).unwrap();
    assert_eq!(
        (
            record["status"].clone(),
            record["interrupted"].clone(),
            record["retries"].clone()
        ),
        (json!("failed"), json!(true), json!(1))
    );
    assert!(record["in_flight"].as_array().is_some_and(|a| !a.is_empty()));
    assert!(record["failure_comment"].is_string());
    pids_dead(&f);
    let before = pids(&f).len();
    assert_eq!(before, 3);
    let again = pass_command(&f).output().unwrap();
    assert!(!again.status.success());
    let same: Value = serde_json::from_slice(&again.stdout).unwrap();
    assert_eq!(same["standing"], "failed");
    assert_eq!(pids(&f).len(), before);
    assert_zero_slot(&f);
    assert!(f.w.credential("w-turn").exists());
    let view = f.w.show();
    assert_eq!(view["journal"]["tasks"][0]["state"]["phase"], "running");
    let comment = record["failure_comment"].as_str().unwrap();
    assert_eq!(
        view["comments"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["id"] == comment
                && c["body"].as_str().unwrap().contains("needs main's action"))
            .count(),
        1
    );
}

#[test]
fn a_mid_turn_acknowledged_correction_resumes_after_abnormal_exit() {
    let f = setup("MID-ACK stop mid-turn.");
    let first = command(&f, &[])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    super::until("the worker takes the task", || {
        (f.w.show()["journal"]["tasks"][0]["state"]["phase"] == json!("running")).then_some(())
    });
    f.w.apply(
        "correction",
        "commander",
        json!({"operation":"comment","thread":TASK,"body":"CORRECTION: acknowledged mid turn"}),
    );
    let out = first.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let interrupted: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(interrupted["standing"], "interrupted");
    let record_path = f.w.store.join("worker-turns/w-turn.json");
    let record: Value = serde_json::from_slice(&fs::read(&record_path).unwrap()).unwrap();
    assert_eq!(
        (record["status"].clone(), record["retries"].clone()),
        (json!("interrupted"), json!(1))
    );
    let view = f.w.show();
    let comment = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "correction")
        .unwrap();
    assert_eq!(comment["acknowledged_by"], json!(["w-turn"]));
    let second = pass_command(&f).output().unwrap();
    assert!(second.status.success(), "{}", String::from_utf8_lossy(&second.stderr));
    let done: Value = serde_json::from_slice(&second.stdout).unwrap();
    assert_eq!(done["standing"], "released");
    assert_zero_slot(&f);
    assert!(!record_path.exists());
    assert!(report_summary(&f.w).contains("acknowledged mid turn"));
    assert_eq!(pids(&f).len(), 2);
    pids_dead(&f);
}

#[test]
fn a_wait_resumed_clean_exit_after_acknowledging_resumes_on_clock_wake() {
    let f = setup_wake("WAIT-FIRST then wait for correction.");
    let first = command(&f, &[]).output().unwrap();
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    let waited: Value = serde_json::from_slice(&first.stdout).unwrap();
    assert_eq!(waited["standing"], "waiting");
    f.w.apply(
        "correction",
        "commander",
        json!({"operation":"comment","thread":TASK,"body":"CORRECTION: STOP-ONCE after wait"}),
    );
    let stopped = command(&f, &[]).output().unwrap();
    assert!(stopped.status.success(), "{}", String::from_utf8_lossy(&stopped.stderr));
    let interrupted: Value = serde_json::from_slice(&stopped.stdout).unwrap();
    assert_eq!(interrupted["standing"], "interrupted");
    let record_path = f.w.store.join("worker-turns/w-turn.json");
    super::until("the clock wakes the interrupted waiting turn to report", || {
        (report_summary(&f.w).contains("STOP-ONCE after wait") && !record_path.exists())
            .then_some(())
    });
    assert_zero_slot(&f);
    assert!(!f.w.credential("w-turn").exists());
    assert_eq!(pids(&f).len(), 3);
    pids_dead(&f);
}
