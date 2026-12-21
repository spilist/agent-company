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
        .filter(|path| {
            path.extension()
                .is_none_or(|extension| extension != "scope")
        })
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
