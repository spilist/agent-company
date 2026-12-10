use std::process::Command;

fn run(args: &[&str]) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(args)
        .output()
        .unwrap();
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
    )
}

#[test]
fn init_writes_one_file_and_check_names_each_drift_with_its_fix() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("workspace.env");
    let file = file.to_str().unwrap().to_owned();
    let (ok, stdout) = run(&[
        "workspace",
        "init",
        &file,
        "--machine",
        "vinc",
        "--tailnet",
        "tailaaa.ts.net",
        "--login",
        "a@x",
        "--main",
        "main",
        "--store",
        directory.path().join("store").to_str().unwrap(),
        "--assets",
        directory.path().join("assets").to_str().unwrap(),
        "--bind",
        "127.0.0.1:4817",
        "--overlord",
        "http://127.0.0.1:9",
        "--cli",
        "codex",
        "--account",
        "codex2",
    ]);
    assert!(ok, "init writes the file: {stdout}");
    let written = std::fs::read_to_string(&file).unwrap();
    assert!(written.contains("ENDPOINT=https://main.tailaaa.ts.net/agent-company"));
    assert!(written.contains("AC_ORIGIN=https://vinc.tailaaa.ts.net"));

    // Changing only the tailnet input makes every derived value stale; --check
    // must name each one with where it is written and the exact fix.
    let changed = written.replace("TAILNET=tailaaa.ts.net", "TAILNET=tailbbb.ts.net");
    std::fs::write(&file, &changed).unwrap();
    let (ok, stdout) = run(&["workspace", "init", &file, "--check"]);
    assert!(!ok, "drift fails the check: {stdout}");
    for key in ["AC_ORIGIN", "ENDPOINT", "PEER_ORIGIN"] {
        assert!(
            stdout.contains(&format!("MISMATCH {key}")),
            "check names {key}: {stdout}"
        );
    }
    assert!(
        stdout.contains("Fix: run `ac workspace init"),
        "check names the fix: {stdout}"
    );

    // Re-running init repairs every derived value from the one input.
    let (ok, stdout) = run(&["workspace", "init", &file]);
    assert!(ok, "init repairs the file: {stdout}");
    let repaired = std::fs::read_to_string(&file).unwrap();
    assert!(repaired.contains("ENDPOINT=https://main.tailbbb.ts.net/agent-company"));
    assert!(repaired.contains("AC_ORIGIN=https://vinc.tailbbb.ts.net"));

    // A missing file is reported with its remedy, never silence.
    let absent = directory
        .path()
        .join("absent.env")
        .to_str()
        .unwrap()
        .to_owned();
    let (ok, stdout) = run(&["workspace", "init", &absent, "--check"]);
    assert!(!ok, "missing file fails the check: {stdout}");
    assert!(
        stdout.contains("MISSING FILE"),
        "check names the missing file: {stdout}"
    );
}
