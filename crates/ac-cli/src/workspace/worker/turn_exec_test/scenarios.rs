use super::*;
use serde_json::json;

#[test]
fn no_newline_final_event_split_across_reads_keeps_text_and_exact_tokens() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("turn.log");
    let launch = spawn(python(
        dir.path(),
        r#"import json, sys
sys.stdout.reconfigure(encoding="utf-8")
print(json.dumps({"thread_id":"sess-split"}), flush=True)
text = "Ω" + "a" * 9000 + "끝"
print(json.dumps({"type":"item.completed","item":{"type":"agent_message","text":text}}, ensure_ascii=False), flush=True)
sys.stdout.write(json.dumps({"type":"turn.completed","usage":{"input_tokens":10,"cached_input_tokens":5,"output_tokens":2}}))
sys.stdout.flush()
"#,
        &[],
    ));
    let mut guard = Guard::default();
    guard.add(launch.pid);
    let mut limit = limits();
    limit.read_size = 64;
    let (exec, elapsed) = collect_bounded(launch, limit, &log, Duration::from_secs(8), |_| Ok(()));
    let expected = format!("Ω{}끝", "a".repeat(9000));
    assert_eq!(exec.exit, Some(0));
    assert!(exec.error.is_none(), "{:?}", exec.error);
    assert_eq!(exec.session.as_deref(), Some("sess-split"));
    assert_eq!(exec.result.as_deref(), Some(expected.as_str()));
    assert_eq!(
        exec.tokens,
        json!({"input":10,"read":5,"write":0,"output":2})
    );
    assert!(elapsed < Duration::from_secs(2), "{elapsed:?}");
}

#[test]
fn a_no_newline_final_event_callback_error_is_recorded_and_the_group_is_killed() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("turn.log");
    let launch = spawn(python(
        dir.path(),
        r#"import json, sys, time
sys.stdout.write(json.dumps({"thread_id":"sess-callback"}))
sys.stdout.flush()
time.sleep(5)
"#,
        &[],
    ));
    let mut guard = Guard::default();
    guard.add(launch.pid);
    let pid = launch.pid;
    let (exec, elapsed) = collect_bounded(launch, limits(), &log, Duration::from_secs(8), |_| {
        Err("callback boom".into())
    });
    assert!(
        exec.error
            .as_deref()
            .is_some_and(|error| error.contains("callback boom")),
        "{:?}",
        exec.error
    );
    assert!(elapsed < Duration::from_secs(3), "{elapsed:?}");
    wait_dead(pid);
}

#[test]
fn a_malformed_complete_line_during_drain_is_recorded_and_kills_the_group() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("turn.log");
    let pid_file = dir.path().join("side.pid");
    let launch = spawn(python(
        dir.path(),
        r#"import json, subprocess, sys
print(json.dumps({"thread_id":"sess-drain"}), flush=True)
p = subprocess.Popen([sys.executable, "-u", "-c",
    "import sys,time; time.sleep(0.1); sys.stdout.write('not json\\n'); sys.stdout.flush(); time.sleep(5)"],
    stdout=sys.stdout, stderr=sys.stderr)
with open(sys.argv[1], "w") as f:
    f.write(str(p.pid))
"#,
        &[pid_file.to_str().unwrap()],
    ));
    let mut guard = Guard::default();
    guard.add(launch.pid);
    let mut limit = limits();
    limit.drain_grace = Duration::from_secs(1);
    let (exec, elapsed) = collect_bounded(launch, limit, &log, Duration::from_secs(8), |_| Ok(()));
    let side: u32 = fs::read_to_string(&pid_file)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    guard.add(side);
    assert!(
        exec.error
            .as_deref()
            .is_some_and(|error| error.contains("not JSON")),
        "{:?}",
        exec.error
    );
    assert!(elapsed < Duration::from_secs(3), "{elapsed:?}");
    wait_dead(side);
}

#[test]
fn a_streaming_survivor_hits_the_cap_during_drain_and_returns_bounded() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("turn.log");
    let pid_file = dir.path().join("stream.pid");
    let launch = spawn(python(
        dir.path(),
        r#"import json, subprocess, sys
print(json.dumps({"thread_id":"sess-cap"}), flush=True)
p = subprocess.Popen([sys.executable, "-u", "-c",
    "import json,sys,time\ntime.sleep(0.05)\nwhile True:\n sys.stdout.write(json.dumps({'pad':'x'*1000})+'\\n'); sys.stdout.flush()"],
    stdout=sys.stdout, stderr=sys.stderr)
with open(sys.argv[1], "w") as f:
    f.write(str(p.pid))
"#,
        &[pid_file.to_str().unwrap()],
    ));
    let mut guard = Guard::default();
    guard.add(launch.pid);
    let mut limit = limits();
    limit.read_cap = 4096;
    limit.drain_grace = Duration::from_secs(2);
    let (exec, elapsed) = collect_bounded(launch, limit, &log, Duration::from_secs(8), |_| Ok(()));
    let side: u32 = fs::read_to_string(&pid_file)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    guard.add(side);
    assert!(
        exec.error
            .as_deref()
            .is_some_and(|error| error.contains("exceeds the limit")),
        "{:?}",
        exec.error
    );
    assert!(elapsed < Duration::from_secs(3), "{elapsed:?}");
    wait_dead(side);
}

#[test]
fn live_output_cap_kills_the_group_and_returns_bounded() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("turn.log");
    let launch = spawn(python(
        dir.path(),
        r#"import json, sys
print(json.dumps({"thread_id":"sess-livecap"}), flush=True)
while True:
    print(json.dumps({"pad": "x" * 1000}), flush=True)
"#,
        &[],
    ));
    let mut guard = Guard::default();
    guard.add(launch.pid);
    let pid = launch.pid;
    let mut limit = limits();
    limit.read_cap = 4096;
    let (exec, elapsed) = collect_bounded(launch, limit, &log, Duration::from_secs(8), |_| Ok(()));
    assert!(
        exec.error
            .as_deref()
            .is_some_and(|error| error.contains("exceeds the limit")),
        "{:?}",
        exec.error
    );
    assert!(elapsed < Duration::from_secs(3), "{elapsed:?}");
    wait_dead(pid);
}

#[test]
fn a_truncated_fragment_at_non_eof_grace_does_not_set_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("turn.log");
    let pid_file = dir.path().join("hold.pid");
    let launch = spawn(python(
        dir.path(),
        r#"import json, subprocess, sys
print(json.dumps({"thread_id":"sess-trunc"}), flush=True)
sys.stdout.write('{"type":"item')
sys.stdout.flush()
p = subprocess.Popen(["/bin/sleep", "5"], stdout=sys.stdout, stderr=sys.stderr)
with open(sys.argv[1], "w") as f:
    f.write(str(p.pid))
"#,
        &[pid_file.to_str().unwrap()],
    ));
    let mut guard = Guard::default();
    guard.add(launch.pid);
    let (exec, elapsed) =
        collect_bounded(launch, limits(), &log, Duration::from_secs(8), |_| Ok(()));
    let holder: u32 = fs::read_to_string(&pid_file)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    guard.add(holder);
    assert_eq!(exec.exit, Some(0));
    assert!(!exec.timed_out);
    assert!(exec.error.is_none(), "{:?}", exec.error);
    assert_eq!(exec.session.as_deref(), Some("sess-trunc"));
    assert!(elapsed < Duration::from_secs(3), "{elapsed:?}");
    wait_dead(holder);
}

#[test]
fn a_late_final_event_after_leader_exit_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("turn.log");
    let launch = spawn(python(
        dir.path(),
        r#"import json, subprocess, sys
print(json.dumps({"thread_id":"sess-late"}), flush=True)
subprocess.Popen([sys.executable, "-u", "-c",
    "import json,sys,time; time.sleep(0.15); print(json.dumps({'type':'item.completed','item':{'type':'agent_message','text':'late-event'}}), flush=True)"],
    stdout=sys.stdout, stderr=sys.stderr)
"#,
        &[],
    ));
    let mut guard = Guard::default();
    guard.add(launch.pid);
    let mut limit = limits();
    limit.drain_grace = Duration::from_secs(1);
    let (exec, elapsed) = collect_bounded(launch, limit, &log, Duration::from_secs(8), |_| Ok(()));
    assert_eq!(exec.exit, Some(0));
    assert!(!exec.timed_out);
    assert!(exec.error.is_none(), "{:?}", exec.error);
    assert_eq!(exec.result.as_deref(), Some("late-event"));
    assert!(elapsed < Duration::from_secs(3), "{elapsed:?}");
}

#[test]
fn a_same_group_descendant_that_closed_the_pipes_survives_a_clean_eof() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("turn.log");
    let pid_file = dir.path().join("closed.pid");
    let launch = spawn(python(
        dir.path(),
        r#"import json, subprocess, sys
print(json.dumps({"thread_id":"sess-closed"}), flush=True)
p = subprocess.Popen(["/bin/sleep", "5"], stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
with open(sys.argv[1], "w") as f:
    f.write(str(p.pid))
print(json.dumps({"type":"item.completed","item":{"type":"agent_message","text":"clean-eof"}}), flush=True)
"#,
        &[pid_file.to_str().unwrap()],
    ));
    let mut guard = Guard::default();
    guard.add(launch.pid);
    let (exec, elapsed) =
        collect_bounded(launch, limits(), &log, Duration::from_secs(8), |_| Ok(()));
    let side: u32 = fs::read_to_string(&pid_file)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    guard.add(side);
    assert_eq!(exec.exit, Some(0));
    assert!(!exec.timed_out);
    assert!(exec.error.is_none(), "{:?}", exec.error);
    assert_eq!(exec.result.as_deref(), Some("clean-eof"));
    assert!(elapsed < Duration::from_secs(2), "{elapsed:?}");
    assert!(
        alive(side),
        "a same-group descendant that closed pipes is not killed on clean EOF"
    );
}

#[test]
fn a_drain_callback_error_is_recorded_and_kills_the_group() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("turn.log");
    let pid_file = dir.path().join("cb.pid");
    let launch = spawn(python(
        dir.path(),
        r#"import json, subprocess, sys
p = subprocess.Popen([sys.executable, "-u", "-c",
    "import sys,time; time.sleep(0.1); sys.stdout.write('{\"thread_id\":\"sess-drain-cb\"}'); sys.stdout.flush(); time.sleep(5)"],
    stdout=sys.stdout, stderr=sys.stderr)
with open(sys.argv[1], "w") as f:
    f.write(str(p.pid))
"#,
        &[pid_file.to_str().unwrap()],
    ));
    let mut guard = Guard::default();
    guard.add(launch.pid);
    let mut limit = limits();
    limit.drain_grace = Duration::from_secs(1);
    let (exec, elapsed) = collect_bounded(launch, limit, &log, Duration::from_secs(8), |_| {
        Err("drain callback boom".into())
    });
    let side: u32 = fs::read_to_string(&pid_file)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    guard.add(side);
    assert!(
        exec.error
            .as_deref()
            .is_some_and(|error| error.contains("drain callback boom")),
        "{:?}",
        exec.error
    );
    assert!(elapsed < Duration::from_secs(3), "{elapsed:?}");
    wait_dead(side);
}

#[test]
fn a_timeout_discards_events_written_after_the_deadline() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("turn.log");
    let launch = spawn(python(
        dir.path(),
        r#"import json, sys, time
print(json.dumps({"thread_id":"sess-timeout"}), flush=True)
time.sleep(1.2)
print(json.dumps({"type":"item.completed","item":{"type":"agent_message","text":"after-deadline"}}), flush=True)
"#,
        &[],
    ));
    let mut guard = Guard::default();
    guard.add(launch.pid);
    let mut limit = limits();
    limit.seconds = 1;
    limit.drain_grace = Duration::from_millis(500);
    let (exec, elapsed) = collect_bounded(launch, limit, &log, Duration::from_secs(8), |_| Ok(()));
    assert!(exec.timed_out);
    assert_eq!(exec.session.as_deref(), Some("sess-timeout"));
    assert!(
        exec.result.is_none(),
        "post-deadline event must be discarded"
    );
    assert!(elapsed < Duration::from_secs(3), "{elapsed:?}");
}
