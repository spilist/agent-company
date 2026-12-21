use sha2::Digest;
use std::{
    fs,
    io::Write,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

const ENV: &[u8] = b"# fixture\r\nexport SAMPLE='fictional-value\nHIDDEN=x'\r\nEMPTY=\"\"\nEMPTY2= # comment\nURL=https://example.invalid?a=b";

fn vault(home: &Path, args: &[&str], input: &[u8], status: i32) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ac"))
        .env("HOME", home)
        .arg("vault")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    let out = child.wait_with_output().unwrap();
    for bytes in [&out.stdout, &out.stderr] {
        let text = String::from_utf8_lossy(bytes);
        assert!(!text.contains("fictional-value") && !text.contains("HIDDEN"));
    }
    assert_eq!(out.status.code(), Some(status), "{out:?}");
    out
}

fn only(dir: &Path) -> PathBuf {
    let files: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(files.len(), 1);
    let path = &files[0];
    for p in [dir, path] {
        assert_eq!(p.metadata().unwrap().permissions().mode() & 0o077, 0);
    }
    path.clone()
}

#[test]
fn roundtrip_rotate_replace_and_delete() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let keys = home.join(".config/agent-company/vault");
    let data = home.join(".local/share/ac-vault");
    let run = |op: &str, input: &[u8], status| vault(home, &[op, "fixture", "live"], input, status);
    let receipt = run("import", ENV, 0);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&receipt.stdout).unwrap(),
        serde_json::json!({"slug":"fixture","destination":"live","settings":{"SAMPLE":true,"EMPTY":false,"EMPTY2":false,"URL":true}})
    );
    assert_eq!(run("list", b"", 0).stdout, receipt.stdout);
    let key = fs::read(only(&keys)).unwrap();
    let body = fs::read(only(&data)).unwrap();
    assert!(!String::from_utf8_lossy(&body).contains("fictional-value"));
    run("verify", ENV, 0);
    run("verify", b"different", 1);
    run("rotate", b"", 0);
    assert_ne!(key, fs::read(only(&keys)).unwrap());
    assert_ne!(body, fs::read(only(&data)).unwrap());
    run("verify", ENV, 0);
    for invalid in [
        "",
        "fictional-value",
        "X=fictional-value\nX=2",
        "X='fictional-value",
        "A=\0",
    ] {
        run("import", invalid.as_bytes(), 2);
    }
    run("verify", ENV, 0);
    let expected = home.join("expected");
    fs::write(&expected, ENV).unwrap();
    vault(
        home,
        &[
            "deliver",
            "fixture",
            "live",
            "--",
            "cmp",
            "-",
            expected.to_str().unwrap(),
        ],
        b"",
        0,
    );
    let muted = vault(home, &["deliver", "fixture", "live", "--", "cat"], b"", 0);
    assert!(muted.stdout.is_empty());
    vault(home, &["deliver", "fixture", "live", "--", "false"], b"", 2);
    run("import", b"NEW=value", 0);
    run("verify", b"NEW=value", 0);
    run("delete", b"", 0);
    run("list", b"", 2);
    for dir in [keys, data] {
        assert_eq!(fs::read_dir(dir).unwrap().count(), 0);
    }
}

#[test]
fn rejects_cross_scope_replay_tampering_and_insecure_paths() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    for (slug, destination) in [("../fixture", "live"), ("fixture", "../live")] {
        vault(home, &["list", slug, destination], b"", 2);
    }
    vault(home, &["import", "fixture", "live"], ENV, 0);
    let key = only(&home.join(".config/agent-company/vault"));
    let file = only(&home.join(".local/share/ac-vault"));
    for (slug, destination) in [("other-fixture", "live"), ("fixture", "test")] {
        let id = sha2::Sha256::digest(format!("ac-vault-v1/{slug}/{destination}"));
        let hex = id.iter().map(|b| format!("{b:02x}")).collect::<String>();
        fs::copy(&file, file.with_file_name(&hex)).unwrap();
        fs::copy(&key, key.with_file_name(format!("{hex}.0"))).unwrap();
        vault(home, &["list", slug, destination], b"", 2);
    }
    fs::set_permissions(&key, fs::Permissions::from_mode(0o644)).unwrap();
    vault(home, &["list", "fixture", "live"], b"", 2);
    fs::set_permissions(&key, fs::Permissions::from_mode(0o600)).unwrap();
    let mut body = fs::read(&file).unwrap();
    body[13] ^= 1;
    fs::write(&file, &body).unwrap();
    vault(home, &["list", "fixture", "live"], b"", 2);
    vault(home, &["import", "fixture", "live"], ENV, 2);
    assert_eq!(fs::read(&file).unwrap(), body);
}

#[test]
fn failed_envelope_write_keeps_prior_key_and_document_usable() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let run = |op: &str, input: &[u8], status| vault(home, &[op, "fixture", "live"], input, status);
    run("import", ENV, 0);
    let blocked = home.join(".local/share/ac-vault/.pending");
    fs::create_dir(&blocked).unwrap();
    run("import", b"NEW=value", 2);
    run("verify", ENV, 0);
    fs::remove_dir(blocked).unwrap();
    run("rotate", b"", 0);
    run("verify", ENV, 0);
    only(&home.join(".config/agent-company/vault"));
}

fn matches(home: &Path, expected: &[u8]) {
    let file = home.join("expected");
    fs::write(&file, expected).unwrap();
    vault(
        home,
        &[
            "deliver",
            "fixture",
            "live",
            "--",
            "cmp",
            "-",
            file.to_str().unwrap(),
        ],
        b"",
        0,
    );
}

#[test]
fn set_prompts_by_name_without_any_shell_and_keeps_other_values() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    vault(
        home,
        &["import", "fixture", "live"],
        b"KEEP='old value'\nID=previous\n",
        0,
    );
    let out = vault(
        home,
        &["set", "fixture", "live", "ID", "SECRET"],
        b"synthetic-id\nsynthetic p@ss\n",
        0,
    );
    let receipt: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        receipt["settings"],
        serde_json::json!({"ID":true,"KEEP":true,"SECRET":true})
    );
    assert!(!String::from_utf8_lossy(&out.stderr).contains("synthetic"));
    matches(
        home,
        b"ID=synthetic-id\nKEEP='old value'\nSECRET='synthetic p@ss'\n",
    );
}

#[test]
fn set_changes_nothing_when_input_stops_empty_or_names_are_bad() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let before: &[u8] = b"ID=previous-id\nKEEP=old\nSECRET=previous-secret\n";
    vault(home, &["import", "fixture", "live"], before, 0);
    for (args, input) in [
        (&["ID", "SECRET"][..], &b"synthetic-id\n"[..]),
        (&["ID", "SECRET"], &b"synthetic-id\nsynthetic-secret"[..]),
        (&["ID"], b"\n"),
        (&["ID"], b"\x03\n"),
        (&["ID"], b"a\\b\n"),
        (&["ID"], b"   \n"),
        (&["ID", "ID"], b"a\nb\n"),
        (&["1BAD"], b"a\n"),
    ] {
        let mut full = vec!["set", "fixture", "live"];
        full.extend(args);
        vault(home, &full, input, 2);
        matches(home, before);
    }
}

#[test]
fn set_creates_a_missing_scope_and_encodes_awkward_values_for_the_reader() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    vault(
        home,
        &["set", "fixture", "live", "ID"],
        b"synthetic p@ss \"q\" # $x\n",
        0,
    );
    let read = Command::new(env!("CARGO_BIN_EXE_ac"))
        .env("HOME", home)
        .args(["vault", "deliver", "fixture", "live", "--", "tee", "got"])
        .current_dir(home)
        .status()
        .unwrap();
    assert!(read.success());
    assert_eq!(
        fs::read_to_string(home.join("got")).unwrap(),
        "ID='synthetic p@ss \"q\" # $x'\n"
    );
}

#[test]
fn set_refuses_settings_beyond_the_limit_and_keeps_the_old_ones() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let mut before = b"BIG=".to_vec();
    before.resize(1024 * 1024 - 8, b'x');
    before.push(b'\n');
    vault(home, &["import", "fixture", "live"], &before, 0);
    let out = vault(home, &["set", "fixture", "live", "MORE"], b"value\n", 2);
    assert!(String::from_utf8_lossy(&out.stderr).contains("nothing changed"));
    matches(home, &before);
}

#[test]
fn set_hides_input_on_a_real_terminal() {
    use std::io::Read;
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let mut child = Command::new("script")
        .args([
            "-qec",
            &format!("{} vault set fixture live ID", env!("CARGO_BIN_EXE_ac")),
            "/dev/null",
        ])
        .env("HOME", home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(child) = child.as_mut() else { return };
    let mut out = child.stdout.take().unwrap();
    let mut seen = Vec::new();
    let mut byte = [0u8; 1];
    while !seen.ends_with(b"ID: ") {
        assert_eq!(out.read(&mut byte).unwrap(), 1, "{seen:?}");
        seen.push(byte[0]);
    }
    std::thread::sleep(std::time::Duration::from_millis(500));
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"synthetic-id\n")
        .unwrap();
    out.read_to_end(&mut seen).unwrap();
    assert!(child.wait().unwrap().success());
    assert!(
        !String::from_utf8_lossy(&seen).contains("synthetic-id"),
        "{seen:?}"
    );
    matches(home, b"ID=synthetic-id\n");
}

#[cfg(target_os = "linux")]
#[test]
fn set_cancels_without_enter_and_restores_the_terminal() {
    use lock_wait::{Terminal, ended};
    use rustix::process::{Pid, Signal, kill_process};
    use std::{io::Read, time::Duration};
    let home = tempfile::tempdir().unwrap();
    let before = b"KEEP=prior\n";
    vault(home.path(), &["import", "fixture", "live"], before, 0);
    enum Cancellation {
        Key(u8),
        External(Signal),
    }
    use Cancellation::{External, Key};
    for event in [
        Key(3),
        Key(4),
        External(Signal::INT),
        External(Signal::TERM),
        External(Signal::HUP),
    ] {
        let mut terminal = Terminal::open();
        let original = terminal.modes();
        let mut child = terminal.set(home.path(), &["A", "B"]);
        terminal.answer(b"A: ", b"fictional-first\n");
        terminal.answer(b"B: ", b"fictional-second");
        match event {
            Key(byte) => terminal.write(&[byte]),
            External(sig) => kill_process(Pid::from_child(&child), sig).unwrap(),
        }
        let code = ended(&mut child, Duration::from_secs(10));
        assert_eq!(code, Some(2), "cancellation waited for Enter");
        assert_eq!(terminal.modes(), original);
        terminal.write(b"next-input\n");
        let mut line = [0u8; 11];
        (&terminal.slave).read_exact(&mut line).unwrap();
        assert_eq!(&line, b"next-input\n");
        matches(home.path(), before);
    }
    vault(
        home.path(),
        &["set", "fixture", "live", "A"],
        b"resumed\n",
        0,
    );
    matches(home.path(), b"A=resumed\nKEEP=prior\n");
}

#[test]
fn set_succeeds_for_two_updates_of_the_same_scope() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    vault(
        home,
        &["import", "fixture", "live"],
        b"KEEP=old\nID=before\n",
        0,
    );
    vault(
        home,
        &["set", "fixture", "live", "ID"],
        b"synthetic-first\n",
        0,
    );
    vault(
        home,
        &["set", "fixture", "live", "ID"],
        b"synthetic-second\n",
        0,
    );
    matches(home, b"ID=synthetic-second\nKEEP=old\n");
    let lock = fs::File::open(home.join(".config/agent-company/vault")).unwrap();
    lock.lock().unwrap();
    let spawn = |value: &str| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_ac"))
            .env("HOME", home)
            .args(["vault", "set", "fixture", "live", "ID"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(value.as_bytes())
            .unwrap();
        child
    };
    let first = spawn("synthetic-first\n");
    std::thread::sleep(std::time::Duration::from_millis(200));
    let second = spawn("synthetic-second\n");
    std::thread::sleep(std::time::Duration::from_millis(200));
    drop(lock);
    for child in [first, second] {
        let out = child.wait_with_output().unwrap();
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        for bytes in [&out.stdout, &out.stderr] {
            let text = String::from_utf8_lossy(bytes);
            assert!(!text.contains("synthetic"), "{text}");
        }
        let row: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(row["settings"], serde_json::json!({"ID":true,"KEEP":true}));
    }
    let final_path = home.join("final");
    vault(
        home,
        &[
            "deliver",
            "fixture",
            "live",
            "--",
            "tee",
            final_path.to_str().unwrap(),
        ],
        b"",
        0,
    );
    let final_value = fs::read_to_string(final_path).unwrap();
    assert!(
        final_value == "ID=synthetic-first\nKEEP=old\n"
            || final_value == "ID=synthetic-second\nKEEP=old\n",
        "{final_value}"
    );
}

#[test]
fn worker_flags_match_the_variable_reader() {
    use ac_cli::workspace::vault::worker_provider_key;
    let home = tempfile::tempdir().unwrap();
    for (document, expected) in [
        ("SAMPLE_ID=fictional # note\n", true),
        ("SAMPLE_ID=$OTHER\n", false),
        ("SAMPLE_ID='fictional' # note\n", true),
    ] {
        for (operation, input) in [("import", document), ("list", ""), ("rotate", "")] {
            let receipt = vault(
                home.path(),
                &[operation, "ac", "worker-codex"],
                input.as_bytes(),
                0,
            );
            let row: serde_json::Value = serde_json::from_slice(&receipt.stdout).unwrap();
            let read = worker_provider_key(home.path(), "codex", "SAMPLE_ID");
            assert_eq!(read.as_deref() == Some("fictional"), expected);
            assert_eq!(row["settings"]["SAMPLE_ID"], expected);
            assert!(!String::from_utf8_lossy(&receipt.stdout).contains("fictional"));
        }
    }
}

#[cfg(target_os = "linux")]
#[path = "command_test/lock_wait.rs"]
mod lock_wait;

#[test]
fn worker_delivery_checks_the_receiver_without_replaying_a_replacement() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let scope = "worker-codex";
    let receiver = |op, input: &[u8], status| vault(b.path(), &[op, "ac", scope], input, status);
    let verify = |status| {
        let output = vault(
            a.path(),
            &[
                "deliver",
                "ac",
                scope,
                "--",
                "env",
                &format!("HOME={}", b.path().display()),
                env!("CARGO_BIN_EXE_ac"),
                "vault",
                "verify",
                "ac",
                scope,
            ],
            b"",
            status,
        );
        assert!(output.stdout.is_empty());
    };
    let document = b"KEY=fictional-value # note\nOTHER='two\nlines'";
    let source = vault(a.path(), &["import", "ac", scope], document, 0);
    let flags = serde_json::from_slice::<serde_json::Value>(&source.stdout).unwrap();
    assert_eq!(
        flags["settings"],
        serde_json::json!({"KEY":true,"OTHER":false})
    );
    receiver("list", b"", 2);
    receiver("import", b"KEY=old", 0);
    verify(2);
    let lost = vault(
        a.path(),
        &[
            "deliver",
            "ac",
            scope,
            "--",
            "env",
            &format!("AC_TEST_RECEIVER={}", b.path().display()),
            std::env::current_exe().unwrap().to_str().unwrap(),
            "--exact",
            "receiver_loses_acknowledgement",
            "--ignored",
        ],
        b"",
        2,
    );
    assert!(lost.stdout.is_empty());
    verify(0);
    assert_eq!(receiver("list", b"", 0).stdout, source.stdout);
    vault(b.path(), &["list", "ac", "worker-other"], b"", 2);
    receiver("import", b"KEY='fictional-value", 2);
    verify(0);
    receiver("delete", b"", 0);
    verify(2);
    receiver("list", b"", 2);
    vault(a.path(), &["verify", "ac", scope], document, 0);
}

#[test]
#[ignore = "receiver subprocess for worker delivery"]
fn receiver_loses_acknowledgement() {
    let mut document = Vec::new();
    std::io::Read::read_to_end(&mut std::io::stdin(), &mut document).unwrap();
    assert_eq!(document, b"KEY=fictional-value # note\nOTHER='two\nlines'");
    vault(
        Path::new(&std::env::var_os("AC_TEST_RECEIVER").unwrap()),
        &["import", "ac", "worker-codex"],
        &document,
        0,
    );
    std::process::exit(77);
}
