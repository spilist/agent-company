use serde_json::{Value, json};
use sha2::Digest;
use std::{
    fs,
    io::Write,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
};

const ENV: &[u8] = b"# fixture\r\nexport SAMPLE='fictional-value\nHIDDEN=x'\r\nEMPTY=\"\"\nEMPTY2= # comment\nURL=https://example.invalid?a=b";

fn start(home: &Path, args: &[&str], input: &[u8], stdout: Stdio) -> Child {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ac"))
        .env("HOME", home)
        .current_dir(home)
        .arg("vault")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(stdout)
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    child
}

fn finish(child: Child, status: i32) -> Output {
    let out = child.wait_with_output().unwrap();
    for bytes in [&out.stdout, &out.stderr] {
        let text = String::from_utf8_lossy(bytes);
        for value in ["fictional", "HIDDEN", "synthetic"] {
            assert!(!text.contains(value), "{text}");
        }
    }
    assert_eq!(out.status.code(), Some(status), "{out:?}");
    out
}

fn vault(home: &Path, args: &[&str], input: &[u8], status: i32) -> Output {
    finish(start(home, args, input, Stdio::piped()), status)
}

fn receipt(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout).unwrap()
}

fn matches(home: &Path, expected: &[u8]) {
    let file = home.join("expected");
    fs::write(&file, expected).unwrap();
    let compare = ["deliver", "fixture", "live", "--", "cmp", "-"];
    let args = [&compare[..], &[file.to_str().unwrap()]].concat();
    vault(home, &args, b"", 0);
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
    let imported = run("import", ENV, 0);
    assert_eq!(
        receipt(&imported),
        json!({"slug":"fixture","destination":"live","settings":{"SAMPLE":true,"EMPTY":false,"EMPTY2":false,"URL":true}})
    );
    assert_eq!(run("list", b"", 0).stdout, imported.stdout);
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
    matches(home, ENV);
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

#[test]
fn set_prompts_by_name_without_any_shell_and_keeps_other_values() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let awkward = b"synthetic p@ss \"q\" # $x\n";
    vault(home, &["set", "fixture", "live", "ID"], awkward, 0);
    matches(home, b"ID='synthetic p@ss \"q\" # $x'\n");
    let before = b"KEEP='old value'\nID=previous\n";
    vault(home, &["import", "fixture", "live"], before, 0);
    let args = ["set", "fixture", "live", "ID", "SECRET"];
    let out = vault(home, &args, b"synthetic-id\nsynthetic p@ss\n", 0);
    let ready = json!({"ID":true,"KEEP":true,"SECRET":true});
    assert_eq!(receipt(&out)["settings"], ready);
    matches(
        home,
        b"ID=synthetic-id\nKEEP='old value'\nSECRET='synthetic p@ss'\n",
    );
}

#[cfg(target_os = "linux")]
#[path = "command_test/receipt.rs"]
mod receipt;

#[test]
fn set_changes_nothing_when_input_stops_empty_names_are_bad_or_the_document_is_full() {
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
    let mut before = b"BIG=".to_vec();
    before.resize(1024 * 1024 - 8, b'x');
    before.push(b'\n');
    vault(home, &["import", "fixture", "live"], &before, 0);
    let out = vault(home, &["set", "fixture", "live", "MORE"], b"value\n", 2);
    assert!(String::from_utf8_lossy(&out.stderr).contains("nothing changed"));
    matches(home, &before);
}

#[test]
fn set_succeeds_for_two_updates_of_the_same_scope() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let before = b"KEEP=old\nID=before\n";
    vault(home, &["import", "fixture", "live"], before, 0);
    for value in [&b"synthetic-one\n"[..], b"synthetic-two\n"] {
        vault(home, &["set", "fixture", "live", "ID"], value, 0);
    }
    matches(home, b"ID=synthetic-two\nKEEP=old\n");
    let set = |value: &str| {
        let args = ["set", "fixture", "live", "ID"];
        start(home, &args, value.as_bytes(), Stdio::piped())
    };
    let lock = fs::File::open(home.join(".config/agent-company/vault")).unwrap();
    lock.lock().unwrap();
    let first = set("synthetic-first\n");
    std::thread::sleep(std::time::Duration::from_millis(200));
    let second = set("synthetic-second\n");
    std::thread::sleep(std::time::Duration::from_millis(200));
    drop(lock);
    for child in [first, second] {
        let settings = &receipt(&finish(child, 0))["settings"];
        assert_eq!(*settings, json!({"ID":true,"KEEP":true}));
    }
    let args = ["deliver", "fixture", "live", "--", "tee", "final"];
    vault(home, &args, b"", 0);
    let stored = fs::read_to_string(home.join("final")).unwrap();
    let either = ["first", "second"].map(|one| format!("ID=synthetic-{one}\nKEEP=old\n"));
    assert!(either.contains(&stored), "{stored}");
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
            let args = [operation, "ac", "worker-codex"];
            let row = receipt(&vault(home.path(), &args, input.as_bytes(), 0));
            let read = worker_provider_key(home.path(), "codex", "SAMPLE_ID");
            assert_eq!(read.as_deref() == Some("fictional"), expected);
            assert_eq!(row["settings"]["SAMPLE_ID"], expected);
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
    let deliver = |program: &[&str], status| {
        let args = [&["deliver", "ac", scope, "--", "env"], program].concat();
        let output = vault(a.path(), &args, b"", status);
        assert!(output.stdout.is_empty());
    };
    let into = format!("HOME={}", b.path().display());
    let ac = env!("CARGO_BIN_EXE_ac");
    let verify = |status| deliver(&[&into, ac, "vault", "verify", "ac", scope], status);
    let document = b"KEY=fictional-value # note\nOTHER='two\nlines'";
    let source = vault(a.path(), &["import", "ac", scope], document, 0);
    assert_eq!(
        receipt(&source)["settings"],
        json!({"KEY":true,"OTHER":false})
    );
    receiver("list", b"", 2);
    receiver("import", b"KEY=old", 0);
    verify(2);
    let lost = format!("AC_TEST_RECEIVER={}", b.path().display());
    let test = std::env::current_exe().unwrap();
    let test = test.to_str().unwrap();
    let receiver_test = ["--exact", "receiver_loses_acknowledgement", "--ignored"];
    deliver(&[&[&lost[..], test], &receiver_test[..]].concat(), 2);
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
