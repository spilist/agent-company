use std::os::unix::fs::PermissionsExt;
use std::process::Command;

fn run(args: &[&str]) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_ac"))
        .env_clear()
        .env("PATH", "/nonexistent")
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

    // A new file passes --check when tailscale confirms its tailnet and
    // host names.
    let bin = directory.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    std::fs::write(
        bin.join("tailscale"),
        "#!/bin/sh\necho '{\"MagicDNSSuffix\":\"tailaaa.ts.net\",\"Self\":{\"HostName\":\"vinc\"}}'\n",
    )
    .unwrap();
    std::fs::set_permissions(
        bin.join("tailscale"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let checked = Command::new(env!("CARGO_BIN_EXE_ac"))
        .env("PATH", path)
        .args(["workspace", "init", &file, "--check"])
        .output()
        .unwrap();
    let checked_out = String::from_utf8_lossy(&checked.stdout);
    assert!(
        checked.status.success(),
        "new file checks clean: {checked_out}"
    );
    assert!(checked_out.contains("all settings agree"));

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

    // A derived-only file keeps unknown lines, keeps its custom AC_ASSETS
    // instead of the default, and its pre-write bytes land in FILE.bak.
    // The fixture is anonymized: no real login, home path or tailnet.
    let installed = directory.path().join("workspace.env");
    let installed = installed.to_str().unwrap().to_owned();
    let original = "# keep me\nAC_STORE=/home/operator/.local/share/agent-company\nAC_BIND=127.0.0.1:4817\nAC_ORIGIN=https://host1.tail1234.ts.net\nAC_COMMANDER_LOGIN=operator@example.com\nAC_OVERLORD=http://127.0.0.1:7378\nAC_OVERLORD_PAGE=https://host1.tail1234.ts.net:7377\nAC_REPOSITORY=/home/operator/codes/agent-company\nAC_SEAT_KEY=seat1\nAC_ASSETS=/custom/assets\n";
    std::fs::write(&installed, original).unwrap();
    std::fs::set_permissions(&installed, std::fs::Permissions::from_mode(0o600)).unwrap();
    let (ok, stdout) = run(&[
        "workspace",
        "init",
        &installed,
        "--machine",
        "host1",
        "--tailnet",
        "NEWTAILNET.ts.net",
        "--login",
        "operator@example.com",
        "--main",
        "host1",
        "--cli",
        "claude,codex",
        "--account",
        "default",
    ]);
    assert!(ok, "init keeps unknown lines: {stdout}");
    let kept = std::fs::read_to_string(&installed).unwrap();
    assert!(kept.contains("AC_REPOSITORY=/home/operator/codes/agent-company"));
    assert!(kept.contains("AC_SEAT_KEY=seat1"));
    assert!(kept.contains("AC_ASSETS=/custom/assets"));
    assert!(kept.contains("\nASSETS=/custom/assets\n"));
    assert!(kept.starts_with("# keep me\n"));
    assert!(kept.find("AC_REPOSITORY").unwrap() < kept.find("AC_SEAT_KEY").unwrap());
    let backup_path = format!("{installed}.bak");
    let backup = std::fs::read_to_string(&backup_path).unwrap();
    assert_eq!(backup, original);
    assert_eq!(
        std::fs::metadata(&backup_path)
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    assert!(
        stdout.contains(&format!("Backup: {backup_path} (restore: cp {backup_path}")),
        "restore phrase is printed: {stdout}"
    );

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

#[test]
fn init_check_ignores_a_machine_without_the_seat_loop() {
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
    ]);
    assert!(ok, "init writes the file: {stdout}");
    let (_, stdout) = run(&["workspace", "init", &file, "--check"]);
    assert!(
        !stdout.contains("seat loop") && !stdout.contains("AC_SEAT"),
        "a machine that does not want the loop passes: {stdout}"
    );
    assert!(!stdout.contains("MISSING KEY CLIS") && !stdout.contains("MISSING KEY ACCOUNT"));
    let written = std::fs::read_to_string(&file).unwrap();
    assert!(!written.contains("CLIS=") && !written.contains("ACCOUNT="));
    std::fs::write(&file, format!("{written}AC_SEAT_KEY=/tmp/nomodifier\n")).unwrap();
    let (ok, stdout) = run(&["workspace", "init", &file, "--check"]);
    assert!(!ok, "partial seat values fail: {stdout}");
    for key in [
        "AC_SEAT_TARGET",
        "AC_WORKER_RESUME_KEY",
        "AC_WORKER_RESUME_TARGET",
    ] {
        assert!(stdout.contains(key), "check names {key}: {stdout}");
    }
}

#[test]
fn init_preserves_handwritten_values_across_rewrites() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("workspace.env");
    let file = file.to_str().unwrap().to_owned();
    let (ok, _) = run(&[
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
    assert!(ok);
    std::fs::write(
        &file,
        format!(
            "{}\nAC_SEAT_KEY=/tmp/seat.key\nAC_SEAT_TARGET=%1\n",
            std::fs::read_to_string(&file).unwrap()
        ),
    )
    .unwrap();
    let (ok, _) = run(&[
        "workspace",
        "init",
        &file,
        "--machine",
        "vinc",
        "--tailnet",
        "tailccc.ts.net",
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
    assert!(ok);
    let written = std::fs::read_to_string(&file).unwrap();
    assert!(written.contains("AC_SEAT_KEY=/tmp/seat.key"), "{written}");
    assert!(written.contains("AC_SEAT_TARGET=%1"), "{written}");
}

#[test]
fn init_check_names_extension_drift_and_missing_revision() {
    use std::os::unix::fs::PermissionsExt;
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let repo = root.join("repo");
    std::fs::create_dir_all(repo.join("extensions/muse")).unwrap();
    std::fs::write(repo.join("extensions/muse/extension.json"), "{\"v\":1}").unwrap();
    std::fs::write(repo.join("extensions/muse/observe.py"), "v1\n").unwrap();
    let git = |args: &[&str]| {
        assert!(
            Command::new("git")
                .args(args)
                .current_dir(&repo)
                .status()
                .unwrap()
                .success()
        );
    };
    git(&["init", "-q"]);
    git(&["config", "user.email", "t@example.test"]);
    git(&["config", "user.name", "Fixture"]);
    git(&["add", "extensions/muse"]);
    git(&["commit", "-qm", "ext"]);
    let rev = String::from_utf8(
        Command::new("git")
            .args(["rev-parse", "HEAD"])
            .current_dir(&repo)
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap()
    .trim()
    .to_owned();
    let store = root.join("store");
    std::fs::create_dir_all(store.join(format!("runtime/releases/{rev}"))).unwrap();
    std::fs::write(store.join("journal.sqlite3"), "journal").unwrap();
    std::os::unix::fs::symlink(
        store.join(format!("runtime/releases/{rev}")),
        store.join("runtime/current"),
    )
    .unwrap();
    let overlord = root.join("overlord");
    let installed = overlord.join("extensions/muse");
    std::fs::create_dir_all(&installed).unwrap();
    std::fs::write(
        overlord.join("extensions.json"),
        "{\"extensions\":{\"muse\":{\"enabled\":true}}}",
    )
    .unwrap();
    std::fs::write(installed.join("extension.json"), "{\"v\":1}").unwrap();
    std::fs::write(installed.join("observe.py"), "stale\n").unwrap();
    let file = root.join("workspace.env");
    let file_text = format!(
        "MACHINE=vinc\nTAILNET=tailaaa.ts.net\nCOMMANDER_LOGIN=op@example.com\nMAIN=main\nSTORE={}\nASSETS=/assets\nBIND=127.0.0.1:4817\nOVERLORD=http://127.0.0.1:9\nCLIS=codex\nACCOUNT=codex2\nAC_ORIGIN=https://vinc.tailaaa.ts.net\nAC_COMMANDER_LOGIN=op@example.com\nAC_OVERLORD_PAGE=https://vinc.tailaaa.ts.net:7377\nAC_STORE={}\nAC_ASSETS=/assets\nAC_BIND=127.0.0.1:4817\nAC_OVERLORD=http://127.0.0.1:9\nENDPOINT=https://main.tailaaa.ts.net/agent-company\nPEER_ORIGIN=https://vinc.tailaaa.ts.net:7377\nAC_REPOSITORY={}\n",
        store.display(),
        store.display(),
        repo.display()
    );
    std::fs::write(&file, &file_text).unwrap();
    let bin = root.join("bin");
    std::fs::create_dir(&bin).unwrap();
    std::fs::write(
        bin.join("tailscale"),
        "#!/bin/sh\necho '{\"MagicDNSSuffix\":\"tailaaa.ts.net\",\"Self\":{\"HostName\":\"vinc\"}}'\n",
    )
    .unwrap();
    std::fs::set_permissions(
        bin.join("tailscale"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    let check = || {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .env("OVERLORD_CONFIG_DIR", &overlord)
            .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
            .args(["workspace", "init", file.to_str().unwrap(), "--check"])
            .output()
            .unwrap()
    };
    let drift = check();
    let out = String::from_utf8_lossy(&drift.stdout);
    assert!(!drift.status.success(), "drift fails: {out}");
    assert!(
        out.contains("MISMATCH muse extension") && out.contains("observe.py"),
        "drift is one line: {out}"
    );
    std::fs::write(installed.join("observe.py"), "v1\n").unwrap();
    let clean = check();
    let out = String::from_utf8_lossy(&clean.stdout);
    assert!(clean.status.success(), "synced checks clean: {out}");
    assert!(out.contains("all settings agree"), "{out}");
    std::fs::remove_file(store.join("runtime/current")).unwrap();
    let gone = check();
    let out = String::from_utf8_lossy(&gone.stdout);
    assert!(!gone.status.success(), "missing revision fails: {out}");
    assert!(out.contains("UNVERIFIED muse extension"), "{out}");
    std::fs::write(overlord.join("extensions.json"), "{[broken").unwrap();
    let broken = check();
    let out = String::from_utf8_lossy(&broken.stdout);
    assert!(!broken.status.success(), "a broken registry fails: {out}");
    assert!(
        out.contains("UNVERIFIED muse extension") && out.contains("is not JSON"),
        "{out}"
    );
}
