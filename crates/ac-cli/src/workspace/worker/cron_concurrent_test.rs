use serde_json::{Value, json};
use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use std::time::{Duration, Instant};
use std::{fs, path::Path};

fn board(ready: usize) -> Vec<u8> {
    let tasks: Vec<Value> = (0..ready)
        .map(|n| json!({"id": format!("t{n}"), "state": {"phase": "ready"}}))
        .collect();
    json!({"actor": "cron", "threads": [], "comments": [], "journal": {"tasks": tasks}})
        .to_string()
        .into_bytes()
}

fn serve(ready: Arc<AtomicUsize>) -> u16 {
    serve_with(move || board(ready.load(Ordering::SeqCst)))
}

fn serve_with(page: impl Fn() -> Vec<u8> + Send + 'static) -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut seen = Vec::new();
            let mut byte = [0u8; 1];
            while !seen.ends_with(b"\r\n\r\n") && stream.read(&mut byte).is_ok_and(|n| n == 1) {
                seen.push(byte[0]);
            }
            let body = page();
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
        }
    });
    port
}

fn wake(root: &Path, port: u16) -> Child {
    let path = format!(
        "{}:{}",
        root.join("bin").display(),
        std::env::var("PATH").unwrap()
    );
    Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["worker", "cron"])
        .arg(root.join("state"))
        .arg(format!("http://127.0.0.1:{port}/agent-company"))
        .arg(root.join("key"))
        .arg(root.join("repo"))
        .arg("codex")
        .env("PATH", path)
        .env("AC_SLOTS", root.join("slots"))
        .env("AC_SLOT_COUNT", "3")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

fn answer(child: Child) -> Value {
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn starts(events: &Path) -> usize {
    fs::read_to_string(events).map_or(0, |text| text.lines().count())
}

fn await_starts(events: &Path, count: usize, what: &str) {
    let began = Instant::now();
    while starts(events) < count {
        assert!(began.elapsed() < Duration::from_secs(60), "{what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn fixture(root: &Path) -> (std::path::PathBuf, std::path::PathBuf, std::path::PathBuf) {
    let (repo, bin, events) = (root.join("repo"), root.join("bin"), root.join("events"));
    fs::create_dir_all(&repo).unwrap();
    fs::create_dir(&bin).unwrap();
    fs::write(root.join("key"), "secret").unwrap();
    for args in [
        &["init", "-q"][..],
        &[
            "-c",
            "user.name=T",
            "-c",
            "user.email=fixture",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "init",
        ][..],
    ] {
        assert!(
            Command::new("git")
                .arg("-C")
                .arg(&repo)
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
    (repo, bin, events)
}

fn script(bin: &Path, body: &str) {
    use std::os::unix::fs::PermissionsExt;
    let fake = bin.join("codex");
    fs::write(&fake, format!(concat!("#!", "/bin/sh\n{}\n"), body)).unwrap();
    fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn wakes_run_members_at_once_until_ready_work_is_covered_and_a_busy_member_hides_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (_repo, bin, events) = fixture(root);
    let fake = bin.join("codex");
    fs::write(
        &fake,
        format!(
            concat!("#!", "/bin/sh\n", "echo \"start $(pwd)\" >> {0}\nwhile [ ! -e {1} ]; do sleep 0.1; done\necho \"end $(pwd)\" >> {0}\n"),
            events.display(),
            root.join("go").display()
        ),
    )
    .unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let ready = Arc::new(AtomicUsize::new(2));
    let port = serve(ready.clone());
    let (first, second) = (wake(root, port), wake(root, port));
    await_starts(&events, 2, "two members never ran together");
    let third = answer(wake(root, port));
    assert_eq!(third["act"], "covered", "{third}");
    assert_eq!(third["live"], 2);
    for slot in fs::read_dir(root.join("slots")).unwrap() {
        let marker = slot.unwrap().path().join("cron-wake.json");
        if let Ok(file) = fs::File::options().write(true).open(&marker) {
            let hour = Duration::from_secs(3600);
            file.set_modified(std::time::SystemTime::now() - hour)
                .unwrap();
        }
    }
    assert_eq!(third["pending"], 2, "{third}");
    let fourth = wake(root, port);
    await_starts(&events, 3, "busy members hid new ready work");
    fs::write(root.join("go"), "").unwrap();
    let results: Vec<Value> = [first, second, fourth].into_iter().map(answer).collect();
    let log = fs::read_to_string(&events).unwrap();
    let lines: Vec<&str> = log.lines().collect();
    assert!(
        lines[..3].iter().all(|line| line.starts_with("start ")),
        "{log}"
    );
    assert!(
        lines[3..].iter().all(|line| line.starts_with("end ")),
        "{log}"
    );
    assert!(
        lines[0] != lines[1] && lines[1] != lines[2] && lines[0] != lines[2],
        "{log}"
    );
    for result in &results {
        assert_eq!(result["act"], "ran", "{result}");
        assert_eq!(result["released"], true, "{result}");
    }
}

#[test]
fn a_turn_that_leaves_an_edit_ends_but_its_slot_is_kept_and_said_so() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (_repo, bin, _events) = fixture(root);
    script(&bin, "echo stray > left-by-the-turn");
    let port = serve(Arc::new(AtomicUsize::new(1)));
    let result = answer(wake(root, port));
    assert_eq!(result["act"], "ran", "{result}");
    assert_eq!(result["ended"]["exit"], 0, "{result}");
    assert_eq!(result["released"], false, "{result}");
    assert!(
        result["release"]
            .as_str()
            .unwrap()
            .contains("left-by-the-turn"),
        "{result}"
    );
    assert_eq!(result["others"]["live"], 0, "{result}");
}

fn markers(root: &Path) -> Vec<std::path::PathBuf> {
    fs::read_dir(root.join("slots"))
        .unwrap()
        .map(|slot| slot.unwrap().path().join("cron-wake.json"))
        .filter(|marker| marker.exists())
        .collect()
}

fn kill(pid: &str) {
    Command::new("kill").args(["-9", pid]).status().unwrap();
}

#[test]
fn an_abandoned_slot_is_released_even_when_the_controller_does_not_answer() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (_repo, bin, events) = fixture(root);
    script(
        &bin,
        &format!(
            "echo \"start $(pwd)\" >> {}\necho $$ > {}\nexec sleep 600",
            events.display(),
            root.join("member.pid").display()
        ),
    );
    let port = serve(Arc::new(AtomicUsize::new(1)));
    let mut claimed = wake(root, port);
    await_starts(&events, 1, "the member never started");
    let began = Instant::now();
    while markers(root)
        .iter()
        .all(|m| !m.with_extension("group").exists())
    {
        assert!(
            began.elapsed() < Duration::from_secs(30),
            "no process group"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    let marker = markers(root).remove(0);
    kill(
        fs::read_to_string(marker.with_extension("group"))
            .unwrap()
            .trim(),
    );
    kill(fs::read_to_string(root.join("member.pid")).unwrap().trim());
    claimed.kill().unwrap();
    claimed.wait().unwrap();
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let unreachable = closed.local_addr().unwrap().port();
    drop(closed);
    let out = wake(root, unreachable).wait_with_output().unwrap();
    assert!(!out.status.success(), "an unanswered board is an error");
    assert!(
        markers(root).is_empty(),
        "the abandoned slot stayed held during the outage"
    );
}

#[test]
fn a_held_network_skips_the_tick_before_the_board_or_a_slot_is_touched() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (_repo, bin, events) = fixture(root);
    script(&bin, &format!("echo start >> {}", events.display()));
    fs::create_dir(root.join("state")).unwrap();
    fs::write(root.join("state").join("network-hold"), "").unwrap();
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let unreachable = closed.local_addr().unwrap().port();
    drop(closed);
    let result = answer(wake(root, unreachable));
    assert_eq!(result["act"], "network_hold", "{result}");
    assert_eq!(result["reason"], "manual", "{result}");
    assert_eq!(starts(&events), 0, "a held network still started a member");
    fs::remove_file(root.join("state").join("network-hold")).unwrap();
    let out = wake(root, unreachable).wait_with_output().unwrap();
    assert!(
        !out.status.success(),
        "with the hold gone the tick reads the board"
    );
}

#[test]
fn a_stopped_task_resumes_when_its_member_died_and_only_an_older_orphan_holds_a_slot() {
    use std::os::unix::process::CommandExt;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (_repo, bin, events) = fixture(root);
    script(
        &bin,
        &format!("echo \"start $(pwd)\" >> {}", events.display()),
    );
    let slot = |args: &[&str]| -> Value {
        let out = Command::new(env!("CARGO_BIN_EXE_ac"))
            .arg("slot")
            .args(args)
            .env("AC_SLOTS", root.join("slots"))
            .env("AC_SLOT_COUNT", "3")
            .output()
            .unwrap();
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let boot = fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap();
    let dead_member = format!("cron2-{}:{}:codex", boot.trim(), u64::MAX / 2);
    let claim = slot(&["claim", root.join("repo").to_str().unwrap(), &dead_member]);
    let tree = claim["tree"].as_str().unwrap();
    let mut orphan = Command::new("sleep")
        .arg("600")
        .current_dir(tree)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .unwrap();
    let stopped = json!({"actor": "cron", "comments": [],
        "threads": [{"id": "th", "session": "cron", "target": {"kind": "task", "id": "t0"}}],
        "journal": {"tasks": [{"id": "t0", "state": {"phase": "running"}, "current_sortie": "s",
            "sorties": [{"id": "s", "owner": "cron"}]}]}})
    .to_string()
    .into_bytes();
    let port = serve_with(move || stopped.clone());
    let result = answer(wake(root, port));
    orphan.kill().unwrap();
    orphan.wait().unwrap();
    assert_eq!(result["act"], "ran", "{result}");
    assert_eq!(result["stopped"], 1, "{result}");
    assert_eq!(starts(&events), 1, "the stopped task was not resumed");
    assert_eq!(result["unrelated"].as_array().unwrap().len(), 1, "{result}");
    assert_eq!(result["others"]["live"], 0, "{result}");
    assert_eq!(
        slot(&["list"])["slots"][0]["owner"],
        dead_member,
        "the orphan's slot stays held"
    );
}
