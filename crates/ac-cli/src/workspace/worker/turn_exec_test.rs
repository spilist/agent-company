use super::*;
use std::{
    os::unix::{fs::PermissionsExt, process::CommandExt},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    time::Instant,
};

#[derive(Default)]
struct Guard(Vec<u32>);

impl Guard {
    fn add(&mut self, pid: u32) {
        self.0.push(pid);
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        for pid in &self.0 {
            if alive(*pid) {
                kill_group_pid(*pid);
            }
        }
    }
}

fn alive(pid: u32) -> bool {
    let Ok(text) = fs::read_to_string(format!("/proc/{pid}/stat")) else {
        return false;
    };
    let state = text
        .rsplit_once(')')
        .and_then(|(_, rest)| rest.split_whitespace().next())
        .unwrap_or_default();
    state != "Z"
}

fn wait_dead(pid: u32) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        if !alive(pid) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!alive(pid), "process {pid} still alive");
}

fn spawn(mut command: Command) -> Launch {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    let child = command.spawn().unwrap();
    let pid = child.id();
    let start = process_start(pid);
    Launch { child, pid, start }
}

fn collect_bounded<F>(
    launch: Launch,
    limits: Limits,
    log: &Path,
    timeout: Duration,
    mut on_session: F,
) -> (Exec, Duration)
where
    F: FnMut(&str) -> Result<()> + Send + 'static,
{
    let log = log.to_path_buf();
    let (tx, rx) = mpsc::channel();
    let start = Instant::now();
    let handle = std::thread::spawn(move || {
        let result = collect_with(launch, limits, &log, &mut on_session)
            .map(|exec| (exec, start.elapsed()))
            .map_err(|error| error.to_string());
        let _ = tx.send(result);
    });
    match rx.recv_timeout(timeout) {
        Ok(Ok(result)) => {
            handle.join().unwrap();
            result
        }
        Ok(Err(error)) => {
            let _ = handle.join();
            panic!("collect failed: {error}");
        }
        Err(_) => panic!("collect did not finish within {timeout:?}"),
    }
}

fn python(dir: &Path, script: &str, args: &[&str]) -> Command {
    static SEQ: AtomicUsize = AtomicUsize::new(0);
    let path = dir.join(format!(
        "scenario-{}.py",
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let text = format!("#!{}\n{script}", concat!("/", "usr/bin/python3"));
    fs::write(&path, text).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    let mut command = Command::new(path);
    command.args(args);
    command
}

fn limits() -> Limits {
    Limits {
        seconds: 5,
        read_cap: READ_CAP,
        drain_grace: Duration::from_millis(250),
        kill_grace: Duration::from_secs(2),
        read_size: 1024,
    }
}

#[test]
fn continuous_stderr_reaches_the_deadline_and_keeps_stdout_events() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("turn.log");
    let launch = spawn(python(
        dir.path(),
        r#"import json, sys, time
print(json.dumps({"thread_id":"sess-cont"}), flush=True)
print(json.dumps({"type":"item.completed","item":{"type":"agent_message","text":"before-loop"}}), flush=True)
while True:
    sys.stderr.write("noise-line\n")
    sys.stderr.flush()
    time.sleep(0.001)
"#,
        &[],
    ));
    let mut guard = Guard::default();
    guard.add(launch.pid);
    let pid = launch.pid;
    let mut limit = limits();
    limit.seconds = 1;
    let (exec, elapsed) = collect_bounded(launch, limit, &log, Duration::from_secs(8), |_| Ok(()));
    assert!(exec.timed_out, "{:?}", exec.error);
    assert_eq!(exec.session.as_deref(), Some("sess-cont"));
    assert_eq!(exec.result.as_deref(), Some("before-loop"));
    assert!(elapsed < Duration::from_secs(4), "{elapsed:?}");
    wait_dead(pid);
}

#[test]
fn surviving_same_group_outputter_returns_bounded_and_is_cleaned_up() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("turn.log");
    let pid_file = dir.path().join("survivor.pid");
    let launch = spawn(python(
        dir.path(),
        r#"import json, subprocess, sys
print(json.dumps({"thread_id":"sess-surv"}), flush=True)
p = subprocess.Popen(["/bin/sleep", "5"], stdout=sys.stdout, stderr=sys.stderr)
with open(sys.argv[1], "w") as f:
    f.write(str(p.pid))
print(json.dumps({"type":"item.completed","item":{"type":"agent_message","text":"survived-report"}}), flush=True)
"#,
        &[pid_file.to_str().unwrap()],
    ));
    let mut guard = Guard::default();
    guard.add(launch.pid);
    let (exec, elapsed) =
        collect_bounded(launch, limits(), &log, Duration::from_secs(8), |_| Ok(()));
    let survivor: u32 = fs::read_to_string(&pid_file)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    guard.add(survivor);
    assert_eq!(exec.exit, Some(0));
    assert!(!exec.timed_out);
    assert!(exec.error.is_none(), "{:?}", exec.error);
    assert_eq!(exec.result.as_deref(), Some("survived-report"));
    assert!(elapsed < Duration::from_secs(3), "{elapsed:?}");
    wait_dead(survivor);
}

#[test]
fn escaped_setsid_outputter_returns_bounded_and_is_not_chased() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("turn.log");
    let pid_file = dir.path().join("escaped.pid");
    let launch = spawn(python(
        dir.path(),
        r#"import json, subprocess, sys
print(json.dumps({"thread_id":"sess-escape"}), flush=True)
p = subprocess.Popen(["setsid", "/bin/sleep", "5"], stdout=sys.stdout, stderr=sys.stderr)
with open(sys.argv[1], "w") as f:
    f.write(str(p.pid))
print(json.dumps({"type":"item.completed","item":{"type":"agent_message","text":"escaped-report"}}), flush=True)
"#,
        &[pid_file.to_str().unwrap()],
    ));
    let mut guard = Guard::default();
    guard.add(launch.pid);
    let (exec, elapsed) =
        collect_bounded(launch, limits(), &log, Duration::from_secs(8), |_| Ok(()));
    let escaped: u32 = fs::read_to_string(&pid_file)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    guard.add(escaped);
    assert_eq!(exec.exit, Some(0));
    assert!(!exec.timed_out);
    assert!(exec.error.is_none(), "{:?}", exec.error);
    assert_eq!(exec.result.as_deref(), Some("escaped-report"));
    assert!(elapsed < Duration::from_secs(3), "{elapsed:?}");
    assert!(alive(escaped), "escaped child should not be chased");
}

#[test]
fn cleanup_spares_an_unrelated_same_user_process_group() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("turn.log");
    let mut guard = Guard::default();
    let mut decoy_command = python(dir.path(), "import time; time.sleep(5)", &[]);
    decoy_command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);
    let mut decoy = decoy_command.spawn().unwrap();
    let decoy_pid = decoy.id();
    guard.add(decoy_pid);
    let pid_file = dir.path().join("survivor.pid");
    let launch = spawn(python(
        dir.path(),
        r#"import json, subprocess, sys
print(json.dumps({"thread_id":"sess-decoy"}), flush=True)
p = subprocess.Popen(["/bin/sleep", "5"], stdout=sys.stdout, stderr=sys.stderr)
with open(sys.argv[1], "w") as f:
    f.write(str(p.pid))
"#,
        &[pid_file.to_str().unwrap()],
    ));
    guard.add(launch.pid);
    let (exec, elapsed) =
        collect_bounded(launch, limits(), &log, Duration::from_secs(8), |_| Ok(()));
    let survivor: u32 = fs::read_to_string(&pid_file)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    guard.add(survivor);
    assert_eq!(exec.exit, Some(0));
    assert!(elapsed < Duration::from_secs(3), "{elapsed:?}");
    wait_dead(survivor);
    assert!(alive(decoy_pid), "decoy process group must survive");
    let _ = decoy.kill();
    let _ = decoy.wait();
}

#[test]
fn a_complete_json_event_without_a_newline_is_fed_while_running() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("turn.log");
    let marker = dir.path().join("marker");
    let launch = spawn(python(
        dir.path(),
        r#"import json, os, sys, time
sys.stdout.write(json.dumps({"thread_id":"sess-marker"}))
sys.stdout.flush()
for _ in range(100):
    if os.path.exists(sys.argv[1]):
        break
    time.sleep(0.05)
else:
    sys.exit(2)
print(json.dumps({"type":"item.completed","item":{"type":"agent_message","text":"after-marker"}}), flush=True)
"#,
        &[marker.to_str().unwrap()],
    ));
    let mut guard = Guard::default();
    guard.add(launch.pid);
    let marker_path = marker.clone();
    let (exec, elapsed) = collect_bounded(
        launch,
        limits(),
        &log,
        Duration::from_secs(8),
        move |session| {
            assert_eq!(session, "sess-marker");
            fs::write(&marker_path, b"seen")?;
            Ok(())
        },
    );
    assert_eq!(exec.exit, Some(0));
    assert!(exec.error.is_none(), "{:?}", exec.error);
    assert_eq!(exec.session.as_deref(), Some("sess-marker"));
    assert_eq!(exec.result.as_deref(), Some("after-marker"));
    assert!(elapsed < Duration::from_secs(2), "{elapsed:?}");
}

#[path = "turn_exec_test/scenarios.rs"]
mod scenarios;
