#![cfg(target_os = "linux")]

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
    let selection: Vec<Value> = (0..ready)
        .map(|n| json!({"task": format!("t{n}"), "candidate": true, "phase": "ready", "ground": "goal", "repository": "ac"}))
        .collect();
    json!({"actor": "cron", "threads": [], "comments": [], "journal": {"tasks": tasks}, "selection": selection})
        .to_string()
        .into_bytes()
}

fn serve(ready: Arc<AtomicUsize>) -> u16 {
    serve_with(move |_| board(ready.load(Ordering::SeqCst)))
}

/// Answers request number `n` (from zero, any method) with `body(n)`.
fn serve_with(body: impl Fn(usize) -> Vec<u8> + Send + 'static) -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for (n, stream) in listener.incoming().enumerate() {
            let Ok(mut stream) = stream else { continue };
            let mut seen = Vec::new();
            let mut byte = [0u8; 1];
            while !seen.ends_with(b"\r\n\r\n") && stream.read(&mut byte).is_ok_and(|n| n == 1) {
                seen.push(byte[0]);
            }
            let body = body(n);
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

#[test]
fn wakes_run_members_at_once_until_ready_work_is_covered_and_a_busy_member_hides_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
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
    ready.store(3, Ordering::SeqCst);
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
fn a_wake_without_a_selection_answer_starts_nothing_even_with_ready_tasks() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("repo")).unwrap();
    fs::create_dir(root.join("bin")).unwrap();
    fs::write(root.join("key"), "secret").unwrap();
    // An older server answers the full snapshot: phase says ready, but no selection rows.
    let port = serve_with(|_| {
        json!({"actor": "cron", "threads": [], "comments": [],
            "journal": {"tasks": [{"id": "ws-state-build-0", "state": {"phase": "ready"}}]}})
        .to_string()
        .into_bytes()
    });
    let result = answer(wake(root, port));
    assert_eq!(result["act"], "unreadable", "{result}");
    assert!(
        result["reason"].as_str().unwrap().contains("selection"),
        "{result}"
    );
    let turns = fs::read_dir(root.join("state")).map_or(0, |dir| {
        dir.filter(|e| {
            e.as_ref()
                .is_ok_and(|e| e.file_name().to_string_lossy().starts_with("turn-"))
        })
        .count()
    });
    assert_eq!(turns, 0, "no turn may start without a selection answer");
}

fn turns(root: &Path) -> usize {
    fs::read_dir(root.join("state")).map_or(0, |dir| {
        dir.filter(|e| {
            e.as_ref()
                .is_ok_and(|e| e.file_name().to_string_lossy().starts_with("turn-"))
        })
        .count()
    })
}

fn bare(root: &Path) {
    fs::create_dir_all(root.join("repo")).unwrap();
    fs::create_dir_all(root.join("bin")).unwrap();
    fs::write(root.join("key"), "secret").unwrap();
}

#[test]
fn a_malformed_selection_or_a_failed_reread_after_a_route_return_starts_nothing() {
    let candidate = json!([{"task": "t0", "candidate": true, "phase": "ready", "ground": "goal", "repository": "ac"}]);
    // A candidate without the reader's own routes could lose an owned continuation.
    let dir = tempfile::tempdir().unwrap();
    bare(dir.path());
    let selection = candidate.clone();
    let port = serve_with(move |_| {
        json!({"actor": "cron", "selection": selection})
            .to_string()
            .into_bytes()
    });
    let result = answer(wake(dir.path(), port));
    assert_eq!(result["act"], "unreadable", "{result}");
    assert_eq!(turns(dir.path()), 0);
    // An owned task without a phase must never be given back: nothing beyond the read is sent.
    let dir = tempfile::tempdir().unwrap();
    bare(dir.path());
    let seen = Arc::new(AtomicUsize::new(0));
    let counted = seen.clone();
    let selection = candidate.clone();
    let port = serve_with(move |_| {
        counted.fetch_add(1, Ordering::SeqCst);
        json!({"actor": "cron", "selection": selection, "comments": [],
            "journal": {"tasks": [{"id": "live", "state": {}}]},
            "threads": [{"id": "live", "target": {"kind": "task", "id": "live"}, "session": "cron", "generation": 3}]})
        .to_string()
        .into_bytes()
    });
    let result = answer(wake(dir.path(), port));
    assert_eq!(result["act"], "unreadable", "{result}");
    assert_eq!(
        seen.load(Ordering::SeqCst),
        1,
        "only the read, no return_thread"
    );
    assert_eq!(turns(dir.path()), 0);
    // A route is returned, then the read that must follow it fails.
    let dir = tempfile::tempdir().unwrap();
    bare(dir.path());
    let port = serve_with(move |n| {
        match n {
        0 => json!({"actor": "cron", "selection": candidate,
            "journal": {"tasks": [{"id": "done", "state": {"phase": "reported"}}]},
            "threads": [{"id": "done", "target": {"kind": "task", "id": "done"}, "session": "cron", "generation": 3}],
            "comments": []}),
        1 => json!({"receipt": "returned"}),
        _ => json!({"actor": "cron"}),
    }
    .to_string()
    .into_bytes()
    });
    let result = answer(wake(dir.path(), port));
    assert_eq!(result["act"], "unreadable", "{result}");
    assert_eq!(turns(dir.path()), 0);
}
