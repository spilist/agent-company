use serde_json::{Value, json};
use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use std::{fs, path::Path};

fn board() -> Vec<u8> {
    json!({"actor": "cron", "threads": [], "comments": [], "journal": {"tasks": [
        {"id": "a", "state": {"phase": "ready"}},
        {"id": "b", "state": {"phase": "ready"}},
    ]}})
    .to_string()
    .into_bytes()
}

fn serve() -> u16 {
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
            let body = board();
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
        .env("AC_SLOT_COUNT", "2")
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

#[test]
fn two_wakes_run_two_members_at_once_and_a_third_finds_the_ready_work_covered() {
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
            "#!/bin/sh\necho \"start $(pwd)\" >> {0}\nsleep 4\necho \"end $(pwd)\" >> {0}\n",
            events.display()
        ),
    )
    .unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let port = serve();
    let (first, second) = (wake(root, port), wake(root, port));
    let began = Instant::now();
    while fs::read_to_string(&events).map_or(0, |text| text.lines().count()) < 2 {
        assert!(
            began.elapsed() < Duration::from_secs(60),
            "two members never ran together"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    let third = answer(wake(root, port));
    assert_eq!(third["act"], "covered", "{third}");
    assert_eq!(third["live"], 2);
    let (first, second) = (answer(first), answer(second));
    let log = fs::read_to_string(&events).unwrap();
    let lines: Vec<&str> = log.lines().collect();
    assert!(
        lines[..2].iter().all(|line| line.starts_with("start ")),
        "{log}"
    );
    assert!(
        lines[2..].iter().all(|line| line.starts_with("end ")),
        "{log}"
    );
    assert_ne!(lines[0], lines[1], "both members used one slot");
    for result in [&first, &second] {
        assert_eq!(result["act"], "ran", "{result}");
        assert_eq!(result["released"], true, "{result}");
    }
}
