use std::os::unix::fs::PermissionsExt;
use std::process::Command;

fn run(args: &[&str]) -> (bool, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
    command.env_clear().env("PATH", "/nonexistent").args(args);
    if args.starts_with(&["workspace", "init"]) {
        command.arg("--no-terminals");
    }
    let output = command.output().unwrap();
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
    )
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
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
        "alpha",
        "--tailnet",
        "tail.test",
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
    let written = std::fs::read_to_string(&file).unwrap();
    assert!(written.contains("ENDPOINT=https://main.tail.test/agent-company"));
    assert!(written.contains("AC_ORIGIN=https://alpha.tail.test"));

    // A new file passes --check when tailscale confirms its tailnet and
    // host names.
    let bin = directory.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    crate::process_support::fixture(&bin.join("tailscale"), "tailscale-json");
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let checked = Command::new(env!("CARGO_BIN_EXE_ac"))
        .env("PATH", path)
        .env("FIXTURE_TAILNET", "tail.test")
        .env("FIXTURE_HOST", "alpha")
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
    let changed = written.replace("TAILNET=tail.test", "TAILNET=tail-two.test");
    let extra =
        "\nEXTRA_ONE=one\nEXTRA_TWO=two\nAC_WORKER_RESUME_KEY=/tmp/old\nAC_LANDING_KEY=/tmp/old\n";
    std::fs::write(&file, changed + extra).unwrap();
    let (ok, stdout) = run(&["workspace", "init", &file, "--check"]);
    assert!(!ok, "drift fails the check: {stdout}");
    for key in ["AC_ORIGIN", "ENDPOINT"] {
        assert!(
            stdout.contains(&format!("MISMATCH {key}")),
            "check names {key}: {stdout}"
        );
    }
    assert!(
        stdout.contains("Fix: run `ac workspace init"),
        "check names the fix: {stdout}"
    );
    assert!(
        !stdout.contains("AC_WORKER_RESUME_KEY") && !stdout.contains("AC_LANDING_KEY"),
        "old main settings are ignored: {stdout}"
    );

    // Re-running init repairs every derived value from the one input.
    let (ok, stdout) = run(&["workspace", "init", &file]);
    assert!(ok, "init repairs the file: {stdout}");
    let repaired = std::fs::read_to_string(&file).unwrap();
    assert!(repaired.contains(extra));
    assert!(repaired.contains("ENDPOINT=https://main.tail-two.test/agent-company"));
    assert!(repaired.contains("AC_ORIGIN=https://alpha.tail-two.test"));

    // A derived-only file keeps unknown lines, keeps its custom AC_ASSETS
    // instead of the default, and its pre-write bytes land in FILE.bak.
    // The fixture is anonymized: no real login, home path or tailnet.
    let installed = directory.path().join("workspace.env");
    let installed = installed.to_str().unwrap().to_owned();
    let original = "# keep me\nAC_STORE=/home/operator/.local/share/agent-company\nAC_BIND=127.0.0.1:4817\nAC_ORIGIN=https://host1.tail1234.ts.net\nAC_COMMANDER_LOGIN=operator@example.com\nAC_OVERLORD=http://127.0.0.1:7378\nAC_OVERLORD_PAGE=https://host1.tail1234.ts.net:7377\nAC_REPOSITORY=/home/operator/codes/agent-company\nAC_SEAT_KEY=seat1\nAC_ASSETS=/custom/assets\n";
    let original = &original.replace("AC_SEAT_KEY=seat1\n", extra)[..];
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
    ]);
    assert!(ok, "init keeps unknown lines: {stdout}");
    let kept = std::fs::read_to_string(&installed).unwrap();
    assert!(kept.contains("AC_REPOSITORY=/home/operator/codes/agent-company"));
    assert!(kept.contains(extra));
    assert!(kept.contains("AC_ASSETS=/custom/assets"));
    assert!(kept.contains("\nASSETS=/custom/assets\n"));
    assert!(kept.starts_with("# keep me\n"));
    assert!(kept.find("AC_REPOSITORY").unwrap() < kept.find("EXTRA_ONE").unwrap());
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
fn init_writes_one_canonical_overlord_contract_and_refuses_roster_replacement() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("workspace.env");
    let hosts = directory.path().join("hosts.env");
    std::fs::write(
        &hosts,
        "# keep me\nOVERLORD_BOARD=https://old.example/agent-company/\nOVERLORD_HOSTS='old host'\nOTHER='x y'\n",
    )
    .unwrap();
    let store = directory.path().join("store");
    let assets = directory.path().join("assets");
    let base = [
        "workspace",
        "init",
        file.to_str().unwrap(),
        "--machine",
        "alpha",
        "--tailnet",
        "tail.test",
        "--login",
        "a@x",
        "--main",
        "main",
        "--store",
        store.to_str().unwrap(),
        "--assets",
        assets.to_str().unwrap(),
        "--bind",
        "127.0.0.1:4817",
        "--overlord",
        "http://127.0.0.1:7378",
        "--terminal-hosts",
        "alpha main",
        "--overlord-port",
        "7443",
        "--board-overlord-page",
        "https://main.tail.test:7443/",
        "--overlord-config",
        hosts.to_str().unwrap(),
    ];
    let refused = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(base)
        .output()
        .unwrap();
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("--replace-terminal-hosts"));
    assert!(
        std::fs::read_to_string(&hosts)
            .unwrap()
            .contains("OVERLORD_HOSTS='old host'")
    );

    let mut replace = base.to_vec();
    replace.push("--replace-terminal-hosts");
    let written = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(&replace)
        .output()
        .unwrap();
    assert!(
        written.status.success(),
        "{}",
        String::from_utf8_lossy(&written.stderr)
    );
    let hosts_text = std::fs::read_to_string(&hosts).unwrap();
    assert!(hosts_text.contains("# keep me\n"));
    assert!(hosts_text.contains("OTHER='x y'\n"));
    assert!(hosts_text.contains("OVERLORD_BOARD='https://main.tail.test/agent-company/'\n"));
    assert!(hosts_text.contains("OVERLORD_HOSTS='alpha main'\n"));
    assert!(hosts_text.contains("OVERLORD_PORT='7443'\n"));
    let settings = std::fs::read_to_string(&file).unwrap();
    assert!(settings.contains("AC_TERMINAL_HOSTS=alpha main\n"));
    assert!(settings.contains("BOARD_OVERLORD_PAGE=https://main.tail.test:7443\n"));
    assert!(settings.contains("AC_BOARD_OVERLORD_PAGE=https://main.tail.test:7443\n"));
    assert!(settings.contains("AC_OVERLORD_PAGE=https://alpha.tail.test:7443\n"));
    assert!(settings.contains("ENDPOINT=https://main.tail.test/agent-company\n"));

    let canary = directory.path().join("pwned");
    let evil = directory.path().join("evil.env");
    std::fs::write(
        &evil,
        format!(
            "OVERLORD_HOSTS={}\n",
            shell_quote(&format!("$(touch {})", canary.display()))
        ),
    )
    .unwrap();
    let sourced = Command::new("/bin/sh")
        .arg("-c")
        .arg(". \"$2\"; . \"$1\"; printf '%s' \"$OVERLORD_HOSTS\"")
        .arg("sh")
        .arg(&hosts)
        .arg(&evil)
        .env("PATH", "/nonexistent")
        .output()
        .unwrap();
    assert!(
        sourced.status.success(),
        "sourcing the generated hosts.env must not execute the roster: {}",
        String::from_utf8_lossy(&sourced.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&sourced.stdout), "alpha main");
    assert!(!canary.exists(), "sourcing executed the quoted value");
}

#[test]
fn init_adopts_an_existing_overlord_port_for_the_whole_contract() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("workspace.env");
    let hosts = directory.path().join("hosts.env");
    std::fs::write(&hosts, "OVERLORD_PORT='7443'\nOTHER='keep me'\n").unwrap();
    let store = directory.path().join("store");
    let assets = directory.path().join("assets");
    let output = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args([
            "workspace",
            "init",
            file.to_str().unwrap(),
            "--machine",
            "alpha",
            "--tailnet",
            "tail.test",
            "--login",
            "a@x",
            "--main",
            "main",
            "--store",
            store.to_str().unwrap(),
            "--assets",
            assets.to_str().unwrap(),
            "--bind",
            "127.0.0.1:4817",
            "--overlord",
            "http://127.0.0.1:7378",
            "--terminal-hosts",
            "alpha main",
            "--overlord-config",
            hosts.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let settings = std::fs::read_to_string(&file).unwrap();
    assert!(settings.contains("AC_OVERLORD_PAGE=https://alpha.tail.test:7443\n"));
    assert!(settings.contains("AC_BOARD_OVERLORD_PAGE=https://main.tail.test:7443\n"));
    let hosts_text = std::fs::read_to_string(&hosts).unwrap();
    assert!(hosts_text.contains("OVERLORD_PORT='7443'\n"));
    assert!(hosts_text.contains("OTHER='keep me'\n"));
}

#[test]
fn a_loopback_only_install_can_write_its_local_overlord_service_without_enabling_terminals() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("workspace.env");
    let hosts = directory.path().join("hosts.env");
    let store = directory.path().join("store");
    let assets = directory.path().join("assets");
    let output = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args([
            "workspace",
            "init",
            file.to_str().unwrap(),
            "--machine",
            "alpha",
            "--tailnet",
            "tail.test",
            "--login",
            "a@x",
            "--main",
            "alpha",
            "--store",
            store.to_str().unwrap(),
            "--assets",
            assets.to_str().unwrap(),
            "--bind",
            "127.0.0.1:4817",
            "--overlord",
            "http://127.0.0.1:7378",
            "--no-terminals",
            "--overlord-config",
            hosts.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let settings = std::fs::read_to_string(&file).unwrap();
    assert!(settings.contains("AC_NO_TERMINALS=1\n"));
    let hosts_text = std::fs::read_to_string(&hosts).unwrap();
    assert!(hosts_text.contains("OVERLORD_HOSTS='alpha'\n"));
    assert!(hosts_text.contains("OVERLORD_BOARD='https://alpha.tail.test/agent-company/'\n"));
    let check = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args([
            "workspace",
            "terminal-check",
            "https://alpha.tail.test/agent-company",
            "--settings",
            file.to_str().unwrap(),
            "--overlord-config",
            hosts.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(check.status.success());
    assert!(String::from_utf8_lossy(&check.stdout).contains("terminals are not enabled"));
}

#[path = "settings/terminals.rs"]
mod terminals;
