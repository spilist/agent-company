use super::*;

fn survivor_pids(f: &Fixture) -> Vec<u32> {
    fs::read_to_string(f.w.store.join("turn-survivors.txt"))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.parse().ok())
        .collect()
}

fn wait_pid_gone(pid: u32) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while std::time::Instant::now() < deadline {
        let gone = match fs::read_to_string(format!("/proc/{pid}/stat")) {
            Err(_) => true,
            Ok(text) => text
                .rsplit_once(')')
                .and_then(|(_, rest)| rest.split_whitespace().next())
                .is_some_and(|state| state == "Z"),
        };
        if gone {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(!Path::new(&format!("/proc/{pid}")).exists(), "survivor pid {pid} still exists");
}

fn wait_survivors_dead(f: &Fixture) {
    for pid in survivor_pids(f) {
        wait_pid_gone(pid);
    }
}

fn output_bounded(mut command: Command, timeout: std::time::Duration) -> std::process::Output {
    use std::io::Read;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let out = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stdout.read_to_end(&mut bytes);
        bytes
    });
    let err = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stderr.read_to_end(&mut bytes);
        bytes
    });
    let deadline = std::time::Instant::now() + timeout;
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return std::process::Output {
                status,
                stdout: out.join().unwrap(),
                stderr: err.join().unwrap(),
            };
        }
        if std::time::Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("command did not finish within {timeout:?}");
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[test]
fn a_reported_turn_with_a_surviving_output_child_releases_its_slot() {
    let f = setup("Finish after a correction.");
    let first = output_bounded(command(&f, &[]), std::time::Duration::from_secs(20));
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    f.w.apply(
        "correction",
        "commander",
        json!({"operation":"comment","thread":TASK,"body":"CORRECTION: SPAWN-AFTER-REPORT report"}),
    );
    let started = std::time::Instant::now();
    let second = output_bounded(command(&f, &[]), std::time::Duration::from_secs(20));
    assert!(second.status.success(), "{}", String::from_utf8_lossy(&second.stderr));
    let done: Value = serde_json::from_slice(&second.stdout).unwrap();
    assert_eq!(
        (done["standing"].clone(), done["turn"].clone(), done["session"].clone()),
        (json!("released"), json!(2), json!("thread-turn-1"))
    );
    assert!(started.elapsed() < std::time::Duration::from_secs(12));
    assert_zero_slot(&f);
    assert!(!f.w.store.join("worker-turns/w-turn.json").exists());
    assert!(report_summary(&f.w).contains("SPAWN-AFTER-REPORT"));
    assert!(!survivor_pids(&f).is_empty());
    wait_survivors_dead(&f);
    pids_dead(&f);
}

#[test]
fn a_waiting_turn_with_a_surviving_output_child_stays_waiting_without_a_rerun() {
    let f = setup("WAIT-FIRST WAIT-SURVIVOR then finish.");
    let started = std::time::Instant::now();
    let first = output_bounded(command(&f, &[]), std::time::Duration::from_secs(20));
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    assert!(started.elapsed() < std::time::Duration::from_secs(12));
    let waited: Value = serde_json::from_slice(&first.stdout).unwrap();
    assert_eq!((waited["standing"].clone(), waited["turn"].clone()), (json!("waiting"), json!(1)));
    assert_zero_slot(&f);
    let record_path = f.w.store.join("worker-turns/w-turn.json");
    let record: Value = serde_json::from_slice(&fs::read(&record_path).unwrap()).unwrap();
    assert_eq!(record["status"], "waiting");
    assert!(record["pid"].is_null() && record["start_ticks"].is_null());
    assert!(record["owner_pid"].is_null() && record["owner_start"].is_null());
    assert!(!survivor_pids(&f).is_empty());
    wait_survivors_dead(&f);
    let before = pids(&f).len();
    assert_eq!(before, 1);
    let later = output_bounded(pass_command(&f), std::time::Duration::from_secs(10));
    assert!(later.status.success(), "{}", String::from_utf8_lossy(&later.stderr));
    let after: Value = serde_json::from_slice(&later.stdout).unwrap();
    assert_eq!(after["standing"], "waiting");
    assert_eq!(pids(&f).len(), before, "a waiting turn with no message is not restarted");
    assert!(record_path.exists());
    let view = f.w.show();
    assert!(view["comments"].as_array().unwrap().iter().all(|comment| {
        !comment["body"]
            .as_str()
            .unwrap_or_default()
            .contains("stopped before completing")
    }));
}

#[test]
fn an_unreported_turn_with_a_surviving_output_child_recovers_on_pass() {
    let f = setup("STOP-ONCE then report.");
    let first = output_bounded(command(&f, &[]), std::time::Duration::from_secs(20));
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    let between: Value = serde_json::from_slice(&first.stdout).unwrap();
    assert_eq!(between["standing"], "between");
    f.w.apply(
        "correction",
        "commander",
        json!({"operation":"comment","thread":TASK,"body":"CORRECTION: STOP-ONCE SPAWN-ON-STOP resume"}),
    );
    let started = std::time::Instant::now();
    let stopped = output_bounded(command(&f, &[]), std::time::Duration::from_secs(20));
    assert!(stopped.status.success(), "{}", String::from_utf8_lossy(&stopped.stderr));
    let interrupted: Value = serde_json::from_slice(&stopped.stdout).unwrap();
    assert_eq!(interrupted["standing"], "interrupted");
    assert!(started.elapsed() < std::time::Duration::from_secs(12));
    let record_path = f.w.store.join("worker-turns/w-turn.json");
    let record: Value = serde_json::from_slice(&fs::read(&record_path).unwrap()).unwrap();
    assert_eq!((record["status"].clone(), record["retries"].clone()), (json!("interrupted"), json!(1)));
    assert_zero_slot(&f);
    assert!(!survivor_pids(&f).is_empty());
    wait_survivors_dead(&f);
    assert_eq!(pids(&f).len(), 2);
    let second = output_bounded(pass_command(&f), std::time::Duration::from_secs(20));
    assert!(second.status.success(), "{}", String::from_utf8_lossy(&second.stderr));
    let done: Value = serde_json::from_slice(&second.stdout).unwrap();
    assert_eq!(done["standing"], "released");
    assert_eq!(pids(&f).len(), 3);
    assert_zero_slot(&f);
    assert!(!record_path.exists());
    assert!(report_summary(&f.w).contains("STOP-ONCE SPAWN-ON-STOP resume"));
    wait_survivors_dead(&f);
    pids_dead(&f);
}
