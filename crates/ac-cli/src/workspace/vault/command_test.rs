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

fn shell(shell: &str, home: &Path, script: &str) -> Output {
    let out = Command::new(shell)
        .args(["-c", script])
        .env("HOME", home)
        .env("AC", env!("CARGO_BIN_EXE_ac"))
        .output()
        .unwrap();
    for bytes in [&out.stdout, &out.stderr] {
        let text = String::from_utf8_lossy(bytes);
        assert!(!text.contains("synthetic-id") && !text.contains("synthetic p@ss"));
    }
    out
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
fn set_prompts_by_name_in_bash_and_zsh_and_keeps_other_values() {
    for name in ["bash", "zsh"] {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        vault(
            home,
            &["import", "fixture", "live"],
            b"KEEP='old value'\nID=previous\n",
            0,
        );
        let out = shell(
            name,
            home,
            "printf '%s\\n%s\\n' 'synthetic-id' 'synthetic p@ss' | \"$AC\" vault set fixture live ID SECRET",
        );
        assert_eq!(out.status.code(), Some(0), "{name}: {out:?}");
        let receipt: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(
            receipt["settings"],
            serde_json::json!({"ID":true,"KEEP":true,"SECRET":true})
        );
        matches(
            home,
            b"ID=synthetic-id\nKEEP='old value'\nSECRET='synthetic p@ss'\n",
        );
    }
}

#[test]
fn set_changes_nothing_when_input_stops_empty_or_names_are_bad() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let before: &[u8] = b"KEEP=old\n";
    vault(home, &["import", "fixture", "live"], before, 0);
    for (args, input) in [
        (&["ID", "SECRET"][..], &b"synthetic-id\n"[..]),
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
        .args([
            "vault",
            "deliver",
            "fixture",
            "live",
            "--",
            "sh",
            "-c",
            "cat > got",
        ])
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
fn set_hides_input_on_a_real_terminal_and_restores_it() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let script = r#"
import fcntl, os, pty, subprocess, sys, termios
home, ac = sys.argv[1], sys.argv[2]
master, slave = pty.openpty()
before = termios.tcgetattr(slave)
p = subprocess.Popen([ac, 'vault', 'set', 'fixture', 'live', 'ID'], stdin=slave, stdout=subprocess.PIPE,
    stderr=slave, env={'HOME': home, 'PATH': os.environ['PATH']}, preexec_fn=lambda: (os.setsid(), fcntl.ioctl(0, termios.TIOCSCTTY, 0)))
seen = b''
while b'ID: ' not in seen:
    seen += os.read(master, 1024)
os.write(master, b'synthetic-id\n')
out, _ = p.communicate(timeout=20)
os.set_blocking(master, False)
try:
    seen += os.read(master, 65536)
except OSError:
    pass
assert p.returncode == 0, p.returncode
assert b'synthetic-id' not in seen and b'synthetic-id' not in out, seen
assert termios.tcgetattr(slave) == before
"#;
    let status = Command::new("python3")
        .args(["-I", "-c", script])
        .arg(home)
        .arg(env!("CARGO_BIN_EXE_ac"))
        .status();
    if let Ok(status) = status {
        assert!(status.success());
    }
    matches(home, b"ID=synthetic-id\n");
}
