use super::*;

#[test]
fn loopback_conversion_clears_the_remote_roster_and_terminal_flags_reenable_it() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("workspace.env");
    let hosts = directory.path().join("hosts.env");
    std::fs::write(
        &file,
        "MACHINE=alpha\nTAILNET=tail.test\nCOMMANDER_LOGIN=a@x\nMAIN=main\nSTORE=/store\nASSETS=/assets\nBIND=127.0.0.1:4817\nOVERLORD=http://127.0.0.1:7378\nOVERLORD_PORT=7377\nTERMINAL_HOSTS=alpha main\nBOARD_OVERLORD_PAGE=https://main.tail.test:7377\nAC_OVERLORD_PAGE=https://alpha.tail.test:7377\nAC_BOARD_OVERLORD_PAGE=https://main.tail.test:7377\nAC_TERMINAL_HOSTS=alpha main\nAC_OVERLORD=http://127.0.0.1:7378\nENDPOINT=https://main.tail.test/agent-company\n",
    )
    .unwrap();
    std::fs::write(
        &hosts,
        "OVERLORD_BOARD='https://main.tail.test/agent-company/'\nOVERLORD_HOSTS='alpha main'\nOVERLORD_PORT='7377'\n",
    )
    .unwrap();
    let run = |extra: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "init", file.to_str().unwrap()])
            .args(extra)
            .output()
            .unwrap()
    };

    let converted = run(&[
        "--no-terminals",
        "--overlord-config",
        hosts.to_str().unwrap(),
        "--replace-terminal-hosts",
    ]);
    assert!(
        converted.status.success(),
        "{}",
        String::from_utf8_lossy(&converted.stderr)
    );
    let settings = std::fs::read_to_string(&file).unwrap();
    assert!(settings.contains("AC_NO_TERMINALS=1\n"), "{settings}");
    assert!(settings.contains("AC_TERMINAL_HOSTS=alpha\n"), "{settings}");
    assert!(
        !settings.contains("AC_TERMINAL_HOSTS=alpha main\n"),
        "{settings}"
    );
    assert!(settings.contains("BOARD_OVERLORD_PAGE=\n"), "{settings}");
    assert!(
        settings.contains("AC_BOARD_OVERLORD_PAGE=https://alpha.tail.test:7377\n"),
        "{settings}"
    );
    assert!(
        !settings.contains("AC_BOARD_OVERLORD_PAGE=https://main.tail.test"),
        "{settings}"
    );
    let hosts_text = std::fs::read_to_string(&hosts).unwrap();
    assert!(
        hosts_text.contains("OVERLORD_HOSTS='alpha'\n"),
        "{hosts_text}"
    );
    assert!(
        hosts_text.contains("OVERLORD_BOARD='https://alpha.tail.test/agent-company/'\n"),
        "{hosts_text}"
    );
    assert!(
        hosts_text.contains("OVERLORD_BOARD_OVERLORD_ORIGIN='https://alpha.tail.test:7377'\n"),
        "{hosts_text}"
    );
    let check = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args([
            "workspace",
            "terminal-check",
            "https://main.tail.test/agent-company",
            "--settings",
            file.to_str().unwrap(),
            "--overlord-config",
            hosts.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(check.status.success());
    assert!(String::from_utf8_lossy(&check.stdout).contains("terminals are not enabled"));

    let repeated = run(&["--overlord-config", hosts.to_str().unwrap()]);
    assert!(
        repeated.status.success(),
        "{}",
        String::from_utf8_lossy(&repeated.stderr)
    );
    let settings = std::fs::read_to_string(&file).unwrap();
    assert!(settings.contains("AC_NO_TERMINALS=1\n"), "{settings}");
    assert!(
        settings.contains("AC_BOARD_OVERLORD_PAGE=https://alpha.tail.test:7377\n"),
        "{settings}"
    );
    let hosts_text = std::fs::read_to_string(&hosts).unwrap();
    assert!(
        hosts_text.contains("OVERLORD_BOARD='https://alpha.tail.test/agent-company/'\n"),
        "{hosts_text}"
    );
    assert!(
        hosts_text.contains("OVERLORD_HOSTS='alpha'\n"),
        "{hosts_text}"
    );

    let reenabled = run(&[
        "--terminal-hosts",
        "alpha main",
        "--overlord-config",
        hosts.to_str().unwrap(),
        "--replace-terminal-hosts",
    ]);
    assert!(
        reenabled.status.success(),
        "{}",
        String::from_utf8_lossy(&reenabled.stderr)
    );
    let settings = std::fs::read_to_string(&file).unwrap();
    assert!(settings.contains("AC_NO_TERMINALS=0\n"), "{settings}");
    assert!(
        settings.contains("AC_TERMINAL_HOSTS=alpha main\n"),
        "{settings}"
    );
    assert!(
        settings.contains("AC_BOARD_OVERLORD_PAGE=https://main.tail.test:7377\n"),
        "{settings}"
    );
    let hosts_text = std::fs::read_to_string(&hosts).unwrap();
    assert!(
        hosts_text.contains("OVERLORD_BOARD_OVERLORD_ORIGIN='https://main.tail.test:7377'\n"),
        "{hosts_text}"
    );
    let check = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args([
            "workspace",
            "terminal-check",
            "https://main.tail.test/agent-company",
            "--settings",
            file.to_str().unwrap(),
            "--overlord-config",
            hosts.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!check.status.success());
    assert!(!String::from_utf8_lossy(&check.stdout).contains("terminals are not enabled"));
}

#[test]
fn loopback_conversion_refuses_to_leave_remote_overlord_authority() {
    let directory = tempfile::tempdir().unwrap();
    let home = directory.path().join("home");
    let overlord_dir = home.join(".config/overlord");
    std::fs::create_dir_all(&overlord_dir).unwrap();
    let hosts = overlord_dir.join("hosts.env");
    std::fs::write(
        &hosts,
        "OVERLORD_BOARD='https://main.tail.test/agent-company/'\nOVERLORD_HOSTS='alpha main'\nOVERLORD_PORT='7377'\nOVERLORD_BOARD_OVERLORD_ORIGIN='https://main.tail.test:7377'\n",
    )
    .unwrap();
    let file = directory.path().join("workspace.env");
    std::fs::write(
        &file,
        "MACHINE=alpha\nTAILNET=tail.test\nCOMMANDER_LOGIN=a@x\nMAIN=main\nSTORE=/store\nASSETS=/assets\nBIND=127.0.0.1:4817\nOVERLORD=http://127.0.0.1:7378\nOVERLORD_PORT=7377\nTERMINAL_HOSTS=alpha main\nAC_OVERLORD_PAGE=https://alpha.tail.test:7377\nAC_BOARD_OVERLORD_PAGE=https://main.tail.test:7377\nAC_TERMINAL_HOSTS=alpha main\nAC_OVERLORD=http://127.0.0.1:7378\nENDPOINT=https://main.tail.test/agent-company\n",
    )
    .unwrap();
    let refused = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args([
            "workspace",
            "init",
            file.to_str().unwrap(),
            "--no-terminals",
        ])
        .env("HOME", &home)
        .output()
        .unwrap();
    assert!(!refused.status.success());
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("still lists remote Overlord hosts"),
        "{}",
        String::from_utf8_lossy(&refused.stderr)
    );
    assert!(
        !std::fs::read_to_string(&file)
            .unwrap()
            .contains("AC_NO_TERMINALS=1")
    );

    let converted = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args([
            "workspace",
            "init",
            file.to_str().unwrap(),
            "--no-terminals",
            "--overlord-config",
            hosts.to_str().unwrap(),
            "--replace-terminal-hosts",
        ])
        .env("HOME", &home)
        .output()
        .unwrap();
    assert!(
        converted.status.success(),
        "{}",
        String::from_utf8_lossy(&converted.stderr)
    );
    let hosts_text = std::fs::read_to_string(&hosts).unwrap();
    assert!(
        hosts_text.contains("OVERLORD_HOSTS='alpha'\n"),
        "{hosts_text}"
    );
    assert!(hosts_text.contains("OVERLORD_BOARD='https://alpha.tail.test/agent-company/'\n"));
    assert!(hosts_text.contains("OVERLORD_BOARD_OVERLORD_ORIGIN='https://alpha.tail.test:7377'\n"));
}

#[test]
fn loopback_conversion_refuses_a_default_overlord_with_only_remote_board_authority() {
    let directory = tempfile::tempdir().unwrap();
    let home = directory.path().join("home");
    let overlord_dir = home.join(".config/overlord");
    std::fs::create_dir_all(&overlord_dir).unwrap();
    let hosts = overlord_dir.join("hosts.env");
    std::fs::write(
        &hosts,
        "OVERLORD_BOARD='https://main.tail.test/agent-company/'
OVERLORD_HOSTS='alpha'
OVERLORD_PORT='7377'
OVERLORD_BOARD_OVERLORD_ORIGIN='https://main.tail.test:7377'
",
    )
    .unwrap();
    let file = directory.path().join("workspace.env");
    std::fs::write(
        &file,
        "MACHINE=alpha\nTAILNET=tail.test\nCOMMANDER_LOGIN=a@x\nMAIN=main\nSTORE=/store\nASSETS=/assets\nBIND=127.0.0.1:4817\nOVERLORD=http://127.0.0.1:7378\nOVERLORD_PORT=7377\nTERMINAL_HOSTS=alpha main\nBOARD_OVERLORD_PAGE=https://main.tail.test:7377\nAC_OVERLORD_PAGE=https://alpha.tail.test:7377\nAC_BOARD_OVERLORD_PAGE=https://main.tail.test:7377\nAC_TERMINAL_HOSTS=alpha main\nAC_OVERLORD=http://127.0.0.1:7378\nENDPOINT=https://main.tail.test/agent-company\n",
    )
    .unwrap();
    let refused = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args([
            "workspace",
            "init",
            file.to_str().unwrap(),
            "--no-terminals",
        ])
        .env("HOME", &home)
        .output()
        .unwrap();
    assert!(!refused.status.success());
    assert!(
        String::from_utf8_lossy(&refused.stderr)
            .contains("still lists remote Overlord hosts or remote board/origin authority"),
        "{}",
        String::from_utf8_lossy(&refused.stderr)
    );
    assert!(
        !std::fs::read_to_string(&file)
            .unwrap()
            .contains("AC_NO_TERMINALS=1")
    );
}

#[test]
fn changing_main_rewrites_the_canonical_board_overlord_page_and_origin() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("workspace.env");
    let hosts = directory.path().join("hosts.env");
    let store = directory.path().join("store");
    let assets = directory.path().join("assets");
    let base = |main: &str| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
        command.args([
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
            main,
            "--store",
            store.to_str().unwrap(),
            "--assets",
            assets.to_str().unwrap(),
            "--bind",
            "127.0.0.1:4817",
            "--overlord",
            "http://127.0.0.1:7378",
            "--overlord-config",
            hosts.to_str().unwrap(),
        ]);
        command
    };
    let first = base("main")
        .args(["--terminal-hosts", "alpha main mac"])
        .output()
        .unwrap();
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let changed = base("mac").output().unwrap();
    assert!(
        changed.status.success(),
        "{}",
        String::from_utf8_lossy(&changed.stderr)
    );
    let settings = std::fs::read_to_string(&file).unwrap();
    assert!(settings.contains("ENDPOINT=https://mac.tail.test/agent-company\n"));
    assert!(settings.contains("AC_BOARD_OVERLORD_PAGE=https://mac.tail.test:7377\n"));
    assert!(!settings.contains("AC_BOARD_OVERLORD_PAGE=https://main.tail.test"));
    let hosts_text = std::fs::read_to_string(&hosts).unwrap();
    assert!(hosts_text.contains("OVERLORD_BOARD='https://mac.tail.test/agent-company/'\n"));
    assert!(hosts_text.contains("OVERLORD_BOARD_OVERLORD_ORIGIN='https://mac.tail.test:7377'\n"));

    let missing = base("other").output().unwrap();
    assert!(!missing.status.success());
    assert!(
        String::from_utf8_lossy(&missing.stderr).contains("AC_TERMINAL_HOSTS must include"),
        "{}",
        String::from_utf8_lossy(&missing.stderr)
    );
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .contains("ENDPOINT=https://mac.tail.test/agent-company\n")
    );
}
