#![cfg(target_os = "linux")]

#[path = "cron_admission_test.rs"]
mod admission;
#[path = "../../testing/executable.rs"]
pub mod executable;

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
    let selection: Vec<Value> = (0..ready)
        .map(|n| {
            json!({"task": format!("t{n}"), "candidate": true, "phase": "ready",
            "ground": "goal", "repository": "ac", "route":"open", "blocked":[], "rank":2,
            "goal":{"mission":"m","remaining":1}})
        })
        .collect();
    json!({"actor": "cron", "threads": [], "journal": {"tasks": []}, "selection": selection})
        .to_string()
        .into_bytes()
}

fn serve(ready: Arc<AtomicUsize>) -> u16 {
    serve_with(move |_| board(ready.load(Ordering::SeqCst)))
}

fn serve_with(body: impl Fn(usize) -> Vec<u8> + Send + 'static) -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for (n, stream) in listener.incoming().enumerate() {
            let Ok(mut stream) = stream else { continue };
            let mut seen = Vec::new();
            let mut byte = [0u8; 1];
            while !seen.ends_with(b"\r\n\r\n") && stream.read_exact(&mut byte).is_ok() {
                seen.push(byte[0]);
            }
            let body = as_wake(&body(n));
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

fn as_wake(body: &[u8]) -> Vec<u8> {
    let mut view: Value = serde_json::from_slice(body).unwrap();
    view["own"] = json!({"tasks": view["journal"]["tasks"], "threads": view["threads"]});
    view["view"] = json!("wake");
    if view["starts"].is_null() {
        view["starts"] = json!({"enabled": true, "skip": [], "version": 0});
    }
    view.to_string().into_bytes()
}

fn wake(root: &Path, port: u16) -> Child {
    wake_command(root, port, "codex").spawn().unwrap()
}

fn wake_command(root: &Path, port: u16, clis: &str) -> Command {
    let codex = root.join(".codex");
    let _ = fs::create_dir_all(&codex);
    if !codex.join("auth.json").exists() {
        let _ = fs::write(
            codex.join("auth.json"),
            r#"{"tokens":{"account_id":"account-private"}}"#,
        );
    }
    if !root.join(".claude.json").exists() {
        let _ = fs::write(
            root.join(".claude.json"),
            r#"{"oauthAccount":{"accountUuid":"account-private"}}"#,
        );
    }
    let overlord = admission::serve_overlord();
    let path = format!(
        "{}:{}",
        root.join("bin").display(),
        std::env::var("PATH").unwrap()
    );
    let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
    command
        .args(["worker", "cron"])
        .arg(root.join("state"))
        .arg(format!("http://127.0.0.1:{port}/agent-company"))
        .arg(root.join("key"))
        .arg(root.join("repo"))
        .arg(clis)
        .env("PATH", path)
        .env("AC_SLOTS", root.join("slots"))
        .env("AC_WORKER_LOADAVG_FILE", "/nonexistent")
        .env("AC_OVERLORD", format!("http://127.0.0.1:{overlord}"))
        .env("HOME", root)
        .env("AC_SLOT_COUNT", "3")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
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

fn member(root: &Path, script: &str) {
    bare(root);
    let (repo, fake) = (root.join("repo"), root.join("bin/codex"));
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
    executable::script(&fake, format!(concat!("#!", "/bin/sh\n{}"), script));
}

#[test]
fn wakes_run_members_at_once_until_ready_work_is_covered_and_a_busy_member_hides_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let events = root.join("events");
    member(
        root,
        &format!(
            "echo \"start $(pwd)\" >> {0}\nwhile [ ! -e {1} ]; do sleep 0.1; done\necho \"end $(pwd)\" >> {0}\n",
            events.display(),
            root.join("go").display()
        ),
    );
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
    let port = serve_with(|_| {
        json!({"actor": "cron", "threads": [],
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

fn unreadable(port: u16) {
    let dir = tempfile::tempdir().unwrap();
    bare(dir.path());
    let result = answer(wake(dir.path(), port));
    assert_eq!(result["act"], "unreadable", "{result}");
    assert_eq!(turns(dir.path()), 0);
}

fn bare(root: &Path) {
    fs::create_dir_all(root.join("repo")).unwrap();
    fs::create_dir_all(root.join("bin")).unwrap();
    fs::write(root.join("key"), "secret").unwrap();
}

#[test]
fn a_malformed_selection_or_a_failed_reread_after_a_route_return_starts_nothing() {
    let candidate = serde_json::from_slice::<Value>(&board(1)).unwrap()["selection"].take();
    let selection = candidate.clone();
    let port = serve_with(move |_| {
        json!({"actor": "cron", "selection": selection})
            .to_string()
            .into_bytes()
    });
    unreadable(port);
    let seen = Arc::new(AtomicUsize::new(0));
    let counted = seen.clone();
    let selection = candidate.clone();
    let port = serve_with(move |_| {
        counted.fetch_add(1, Ordering::SeqCst);
        json!({"actor": "cron", "selection": selection,
            "journal": {"tasks": [{"id": "live", "state": {}}]},
            "threads": [{"id": "live", "target": {"kind": "task", "id": "live"}, "session": "cron", "generation": 3}]})
        .to_string()
        .into_bytes()
    });
    unreadable(port);
    assert_eq!(seen.load(Ordering::SeqCst), 1, "no return_thread");
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let port = serve_with(move |n| {
        count.fetch_add(1, Ordering::SeqCst);
        match n {
        0 => json!({"actor": "cron", "selection": candidate,
            "journal": {"tasks": [{"id": "done", "state": {"phase": "accepted"}, "sorties":[], "current_sortie":null}]},
            "threads": [{"id": "done", "target": {"kind": "task", "id": "done"}, "session": "cron", "generation": 3}]}),
        1 => json!({"receipt": "returned"}),
        _ => json!({"actor": "cron"}),
    }
    .to_string()
    .into_bytes()
    });
    unreadable(port);
    assert_eq!(calls.load(Ordering::SeqCst), 3);
}

fn rejected(view: Value) {
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let port = serve_with(move |_| {
        count.fetch_add(1, Ordering::SeqCst);
        view.to_string().into_bytes()
    });
    unreadable(port);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn contradictory_candidates_never_start_a_turn() {
    let view: Value = serde_json::from_slice(&board(1)).unwrap();
    for patch in [
        json!({"phase":"reported"}),
        json!({"phase":"running"}),
        json!({"phase":"waiting"}),
        json!({"task":" "}),
        json!({"blocked":[{"code":"held"}]}),
        json!({"route":"assigned"}),
        json!({"route":"mine"}),
        json!({"goal":null}),
        json!({"rank":0}),
        json!({"ground":null}),
        json!({"repository":null}),
    ] {
        let mut bad = view.clone();
        bad["selection"][0]
            .as_object_mut()
            .unwrap()
            .extend(patch.as_object().unwrap().clone());
        rejected(bad);
    }
    for key in ["phase", "blocked", "route", "task", "candidate"] {
        let mut bad = view.clone();
        bad["selection"][0].as_object_mut().unwrap().remove(key);
        rejected(bad);
    }
    let other = json!({"task":"other","phase":"reported","candidate":true});
    for extra in [other, view["selection"][0].clone()] {
        let mut bad = view.clone();
        bad["selection"].as_array_mut().unwrap().push(extra);
        rejected(bad);
    }
}

#[test]
fn an_unread_message_wakes_its_waiting_task_three_times_and_a_new_one_again() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let exit = root.join("exit");
    member(root, &format!("exit $(cat {})\n", exit.display()));
    let unread = Arc::new(std::sync::Mutex::new(json!(["m1"])));
    let shown = unread.clone();
    let port = serve_with(move |_| waiting(&shown.lock().unwrap(), false));
    for (code, ids, act) in [
        ("1", json!(["m1"]), "ran"),
        ("0", json!(["m1"]), "ran"),
        ("0", json!(["m1"]), "ran"),
        ("0", json!(["m1"]), "ran"),
        ("0", json!(["m1"]), "idle"),
        ("0", json!(["m1", "m2"]), "ran"),
        ("0", json!(["m1"]), "idle"),
        ("0", json!(["edit-1"]), "ran"),
    ] {
        fs::write(&exit, code).unwrap();
        *unread.lock().unwrap() = ids.clone();
        let result = answer(wake(root, port));
        assert_eq!(result["act"], act, "{code} {ids}: {result}");
        let spent = result["offers_spent"] == json!(["w: m1"]);
        assert_eq!(spent, act == "idle", "{result}");
    }
}

fn waiting(unread: &Value, released: bool) -> Vec<u8> {
    let blocked = &[json!({"code":"phase"})][usize::from(released)..];
    json!({"actor":"cron","selection":[{"task":"w","phase":"waiting","candidate":released,
        "ground":"recovery","repository":"ac","rank":1,"goal":{"mission":"m","remaining":1},
        "route":"mine","blocked":blocked}],
        "journal":{"tasks":[{"id":"w","state":{"phase":"waiting"},"current_sortie":"s",
            "sorties":[{"id":"s","owner":"cron"}],"unread":unread}]},
        "threads":[{"id":"w","target":{"kind":"task","id":"w"},"generation":1,"session":"cron"}]})
    .to_string()
    .into_bytes()
}

#[test]
fn a_killed_wake_uses_up_its_offer() {
    let dir = tempfile::tempdir().unwrap();
    let turn = dir.path().join("turn");
    let dying = "kill -9 $(cut -d' ' -f4 /proc/$PPID/stat) -$PPID";
    member(
        dir.path(),
        &format!("echo /proc/$$ /proc/$PPID > {}\n{dying}\n", turn.display()),
    );
    let port = serve_with(|_| waiting(&json!(["m1"]), false));
    for _ in 0..3 {
        assert!(!wake(dir.path(), port).wait().unwrap().success());
        let last = fs::read_to_string(&turn).unwrap();
        let until = Instant::now() + Duration::from_secs(20);
        while last.split_whitespace().any(|p| Path::new(p).exists()) {
            assert!(Instant::now() < until, "{last}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    let result = answer(wake(dir.path(), port));
    assert_eq!(result["offers_spent"], json!(["w: m1"]), "{result}");
}

#[test]
fn work_takeable_again_waits_for_the_live_turn_that_had_it() {
    let dir = tempfile::tempdir().unwrap();
    let (root, events) = (dir.path(), dir.path().join("events"));
    let path = events.display();
    let named = "(echo -w; echo -t0) > $AC_CRON_TASKS";
    let lives = format!("until [ -e {path}.go -o $(wc -l < {path}) -gt 1 ]; do sleep 0.1; done");
    member(root, &format!("{named}\necho >> {path}\n{lives}\n"));
    let asked = Arc::new(AtomicUsize::new(0));
    let phase = asked.clone();
    let port = serve_with(move |_| match phase.load(Ordering::SeqCst) {
        0 => waiting(&json!([]), true),
        _ => board(1),
    });
    let first = wake(root, port);
    await_starts(&events, 1, "the first turn");
    let marker = fs::File::open(root.join("slots/1/cron-wake.json")).unwrap();
    marker.set_modified(std::time::UNIX_EPOCH).unwrap();
    for held in ["w (start_held)", "t0 (start_held)"] {
        let result = answer(wake(root, port));
        assert_eq!(result["not_now"], json!([held]), "{result}");
        asked.store(1, Ordering::SeqCst);
    }
    fs::write(format!("{path}.go"), "").unwrap();
    assert_eq!(answer(first)["act"], "ran");
}

#[test]
fn invalid_waiting_evidence_cannot_resume_a_turn() {
    let waiting: Value = serde_json::from_slice(&waiting(&json!(["m1"]), false)).unwrap();
    let mut stale = waiting.clone();
    stale["journal"]["tasks"][0]["sorties"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"new","owner":"other"}));
    rejected(stale);
    let mut conflicting = waiting.clone();
    conflicting["journal"]["tasks"][0]["state"]["phase"] = json!("ready");
    rejected(conflicting);
    let mut missing = waiting.clone();
    missing["journal"]["tasks"][0]
        .as_object_mut()
        .unwrap()
        .remove("unread");
    rejected(missing);
    for unread in [json!("m1"), json!([" "])] {
        let mut malformed = waiting.clone();
        malformed["journal"]["tasks"][0]["unread"] = unread;
        rejected(malformed);
    }
    let mut duplicate = waiting;
    duplicate["journal"]["tasks"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"x","state":{"phase":"cancelled"},"current_sortie":null,"sorties":[]}));
    duplicate["threads"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"w","target":{"kind":"task","id":"x"},"generation":1,"session":"cron"}));
    rejected(duplicate);
}

#[test]
fn secondary_routes_allow_open_candidates_and_finished_routes_return() {
    let mut view: Value = serde_json::from_slice(&board(1)).unwrap();
    view["selection"].as_array_mut().unwrap().push(json!({"task":"r","phase":"reported","candidate":false,"route":"main","blocked":[{"code":"phase"}]}));
    view["threads"] = json!([
        {"id":"extra","target":{"kind":"task","id":"t0"},"session":"cron","generation":1},
        {"id":"x","target":{"kind":"task","id":"x"},"session":"cron","generation":1}
    ]);
    view["journal"]["tasks"] = json!([
        {"id":"t0","state":{"phase":"ready"},"current_sortie":null,"sorties":[]},
        {"id":"x","state":{"phase":"cancelled"},"current_sortie":null,"sorties":[]}
    ]);
    let dir = tempfile::tempdir().unwrap();
    bare(dir.path());
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let port = serve_with(move |n| {
        count.fetch_add(1, Ordering::SeqCst);
        match n {
            0 => view.to_string().into_bytes(),
            1 | 2 => br#"{"receipt":"returned"}"#.to_vec(),
            _ => board(0),
        }
    });
    assert_eq!(answer(wake(dir.path(), port))["act"], "idle");
    assert_eq!(calls.load(Ordering::SeqCst), 4);
}
