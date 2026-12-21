use super::{Command, Stdio, Write, fs, vault};

#[test]
fn set_reports_success_when_the_receipt_sink_is_full() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    vault(home, &["import", "fixture", "live"], b"ID=previous\n", 0);
    let mut child = Command::new(env!("CARGO_BIN_EXE_ac"))
        .env("HOME", home)
        .args(["vault", "set", "fixture", "live", "ID"])
        .stdin(Stdio::piped())
        .stdout(fs::File::create("/dev/full").unwrap())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"synthetic-new\n")
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let value = ac_cli::workspace::vault::optional_setting(home, "fixture", "live", "ID").unwrap();
    assert_eq!(value.as_deref(), Some("synthetic-new"));
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        out.stderr,
        b"Settings saved, but the readiness receipt could not be written.\n"
    );
}
