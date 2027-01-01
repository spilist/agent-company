use super::*;

#[test]
fn loopback_only_is_disabled_only_when_overlord_has_no_remote_authority() {
    let settings = "MACHINE=alpha\nTAILNET=tail.test\nMAIN=alpha\nAC_NO_TERMINALS=1\nAC_OVERLORD_PAGE=https://alpha.tail.test:7377\nAC_OVERLORD=http://127.0.0.1:7378\nAC_BOARD_OVERLORD_PAGE=https://alpha.tail.test:7377\nAC_TERMINAL_HOSTS=alpha\nENDPOINT=https://alpha.tail.test/agent-company\n";
    let local = "OVERLORD_HOSTS=alpha\nOVERLORD_BOARD=https://alpha.tail.test/agent-company/\nOVERLORD_PORT=7377\nOVERLORD_BOARD_OVERLORD_ORIGIN=https://alpha.tail.test:7377\n";
    assert!(!enabled(settings, local));
    let remote = "OVERLORD_HOSTS='alpha main'\nOVERLORD_BOARD=https://alpha.tail.test/agent-company/\nOVERLORD_PORT=7377\nOVERLORD_BOARD_OVERLORD_ORIGIN=https://alpha.tail.test:7377\n";
    assert!(enabled(settings, remote));
    let remote_board = "OVERLORD_HOSTS=alpha\nOVERLORD_BOARD=https://main.tail.test/agent-company/\nOVERLORD_PORT=7377\nOVERLORD_BOARD_OVERLORD_ORIGIN=https://main.tail.test:7377\n";
    assert!(enabled(settings, remote_board));
    let error = load(
        "https://alpha.tail.test/agent-company",
        settings,
        remote,
        false,
        &BTreeMap::new(),
    )
    .unwrap_err();
    assert_eq!(error.failure, Failure::Mismatch);
    assert!(error.stage.contains("AC_NO_TERMINALS"));
}

#[test]
fn loopback_only_rejects_another_tailnet_or_settings_board_authority() {
    let settings = "MACHINE=alpha\nTAILNET=tail.test\nMAIN=alpha\nAC_NO_TERMINALS=1\nAC_OVERLORD_PAGE=https://alpha.tail.test:7377\nAC_OVERLORD=http://127.0.0.1:7378\nAC_BOARD_OVERLORD_PAGE=https://alpha.tail.test:7377\nAC_TERMINAL_HOSTS=alpha\nENDPOINT=https://alpha.tail.test/agent-company\n";
    let local = "OVERLORD_HOSTS=alpha\nOVERLORD_BOARD=https://alpha.tail.test/agent-company/\nOVERLORD_PORT=7377\nOVERLORD_BOARD_OVERLORD_ORIGIN=https://alpha.tail.test:7377\n";
    assert!(!enabled(settings, local));
    for host in ["alpha.other.example", "127.evil.example"] {
        let bad = format!(
            "OVERLORD_HOSTS=alpha\nOVERLORD_BOARD=https://{host}/agent-company/\nOVERLORD_PORT=7377\nOVERLORD_BOARD_OVERLORD_ORIGIN=https://{host}:7377\n"
        );
        assert!(enabled(settings, &bad), "{host}");
    }
    let bad_settings = settings.replace(
        "AC_BOARD_OVERLORD_PAGE=https://alpha.tail.test:7377",
        "AC_BOARD_OVERLORD_PAGE=https://alpha.other.example:7377",
    );
    assert!(enabled(&bad_settings, local));
    let error = load(
        "https://alpha.tail.test/agent-company",
        &bad_settings,
        local,
        false,
        &BTreeMap::new(),
    )
    .unwrap_err();
    assert_eq!(error.failure, Failure::Mismatch);
    assert!(error.stage.contains("AC_NO_TERMINALS"));
}

#[test]
fn missing_canonical_hosts_are_not_replaced_by_overlord_hosts() {
    let settings = "MACHINE=alpha\nTAILNET=tail.test\nMAIN=main\nAC_OVERLORD_PAGE=https://alpha.tail.test:7377\nAC_OVERLORD=http://127.0.0.1:7378\nAC_BOARD_OVERLORD_PAGE=https://main.tail.test:7377\nENDPOINT=https://main.tail.test/agent-company\n";
    let overlord = "OVERLARD_HOSTS=alpha\nOVERLORD_BOARD=https://main.tail.test/agent-company/\nOVERLORD_HOSTS=alpha\nOVERLORD_PORT=7377\nOVERLORD_BOARD_OVERLORD_ORIGIN=https://main.tail.test:7377\n";
    let error = load(
        "https://main.tail.test/agent-company",
        settings,
        overlord,
        false,
        &BTreeMap::new(),
    )
    .unwrap_err();
    assert_eq!(error.failure, Failure::Mismatch);
    assert!(error.stage.contains("AC_TERMINAL_HOSTS"));
}

#[test]
fn canonical_hosts_must_contain_the_local_machine_too() {
    let settings = "MACHINE=alpha\nTAILNET=tail.test\nMAIN=main\nAC_OVERLORD_PAGE=https://alpha.tail.test:7377\nAC_OVERLORD=http://127.0.0.1:7378\nAC_BOARD_OVERLORD_PAGE=https://main.tail.test:7377\nAC_TERMINAL_HOSTS=main\nENDPOINT=https://main.tail.test/agent-company\n";
    let overlord = "OVERLORD_HOSTS=main\nOVERLORD_BOARD=https://main.tail.test/agent-company/\nOVERLORD_PORT=7377\nOVERLORD_BOARD_OVERLORD_ORIGIN=https://main.tail.test:7377\n";
    let error = load(
        "https://main.tail.test/agent-company",
        settings,
        overlord,
        false,
        &BTreeMap::new(),
    )
    .unwrap_err();
    assert_eq!(error.failure, Failure::Mismatch);
    assert!(error.stage.contains("local host alpha"), "{}", error.stage);
}

#[test]
fn local_overlord_page_does_not_become_the_board_page() {
    let settings = "MACHINE=alpha\nTAILNET=tail.test\nMAIN=main\nCOMMANDER_LOGIN=a@x\nAC_OVERLORD_PAGE=https://alpha.tail.test:7377\nAC_OVERLORD=http://127.0.0.1:7378\nAC_BOARD_OVERLORD_PAGE=https://main.tail.test:7377\nAC_TERMINAL_HOSTS=alpha main\nENDPOINT=https://main.tail.test/agent-company\n";
    let overlord = "OVERLORD_HOSTS=alpha main\nOVERLORD_BOARD=https://main.tail.test/agent-company/\nOVERLORD_PORT=7377\nOVERLORD_BOARD_OVERLORD_ORIGIN=https://main.tail.test:7377\n";
    let contract = load(
        "https://main.tail.test/agent-company",
        settings,
        overlord,
        false,
        &BTreeMap::new(),
    )
    .unwrap();
    assert_eq!(contract.board_overlord, "https://main.tail.test:7377");
    assert_eq!(contract.urls["alpha"], "https://alpha.tail.test:7377");
}

#[test]
fn a_service_name_board_overlord_page_keeps_the_main_host_identity() {
    let settings = "MACHINE=alpha\nTAILNET=tail.test\nMAIN=main\nCOMMANDER_LOGIN=a@x\nOVERLORD_PORT=8443\nAC_OVERLORD_PAGE=https://alpha.tail.test:8443\nAC_OVERLORD=http://127.0.0.1:7378\nBOARD_OVERLORD_PAGE=https://terminals.tail.test:8443\nAC_BOARD_OVERLORD_PAGE=https://terminals.tail.test:8443\nAC_TERMINAL_HOSTS=alpha main\nENDPOINT=https://main.tail.test/agent-company\n";
    let overlord = "OVERLORD_HOSTS=alpha main\nOVERLORD_BOARD=https://main.tail.test/agent-company/\nOVERLORD_PORT=8443\nOVERLORD_BOARD_OVERLORD_ORIGIN=https://terminals.tail.test:8443\n";
    let contract = load(
        "https://main.tail.test/agent-company",
        settings,
        overlord,
        false,
        &BTreeMap::new(),
    )
    .unwrap();
    assert_eq!(contract.board_overlord, "https://terminals.tail.test:8443");
    assert_eq!(contract.board_overlord_host, "main");
    assert_eq!(contract.urls["main"], "https://main.tail.test:8443");
    assert_eq!(contract.connect_urls["main"], "https://main.tail.test:8443");
    assert_eq!(
        contract.board_connect_url,
        "https://terminals.tail.test:8443"
    );
}

#[test]
fn terminal_settings_need_the_commander_login() {
    let settings = "MACHINE=alpha\nTAILNET=tail.test\nMAIN=main\nAC_OVERLORD_PAGE=https://alpha.tail.test:7377\nAC_OVERLORD=http://127.0.0.1:7378\nAC_BOARD_OVERLORD_PAGE=https://main.tail.test:7377\nAC_TERMINAL_HOSTS=alpha main\nENDPOINT=https://main.tail.test/agent-company\n";
    let overlord = "OVERLORD_HOSTS=alpha main\nOVERLORD_BOARD=https://main.tail.test/agent-company/\nOVERLORD_PORT=7377\nOVERLORD_BOARD_OVERLORD_ORIGIN=https://main.tail.test:7377\n";
    let error = load(
        "https://main.tail.test/agent-company",
        settings,
        overlord,
        false,
        &BTreeMap::new(),
    )
    .unwrap_err();
    assert_eq!(error.failure, Failure::Mismatch);
    assert!(error.stage.contains("COMMANDER_LOGIN"), "{}", error.stage);
}

#[test]
fn terminal_enabled_board_pages_must_be_public_https_origins() {
    let base = "MACHINE=alpha\nTAILNET=tail.test\nMAIN=main\nAC_OVERLORD_PAGE=https://alpha.tail.test:7377\nAC_OVERLORD=http://127.0.0.1:7378\nAC_TERMINAL_HOSTS=alpha main\nENDPOINT=https://main.tail.test/agent-company\n";
    let overlord = "OVERLORD_HOSTS=alpha main\nOVERLORD_BOARD=https://main.tail.test/agent-company/\nOVERLORD_PORT=7377\nOVERLORD_BOARD_OVERLORD_ORIGIN=https://main.tail.test:7377\n";
    for bad in [
        "http://127.0.0.1:7377",
        "https://127.0.0.1:7377",
        "http://main.tail.test:7377",
        "https://main.tail.test:7377/path",
    ] {
        let settings = format!("{base}AC_BOARD_OVERLORD_PAGE={bad}\n");
        let error = load(
            "https://main.tail.test/agent-company",
            &settings,
            overlord,
            false,
            &BTreeMap::new(),
        )
        .unwrap_err();
        assert_eq!(error.failure, Failure::Mismatch, "{bad}");
    }
}

#[test]
fn explicit_no_terminals_skips_a_settings_file_without_overlord_authority() {
    assert!(!enabled("STORE=/store\nAC_NO_TERMINALS=1\n", ""));
    let local = "MACHINE=host1\nTAILNET=tail.test\nMAIN=host1\nAC_NO_TERMINALS=1\nOVERLORD=http://127.0.0.1:9\nAC_OVERLORD=http://127.0.0.1:9\nAC_OVERLORD_PAGE=https://host1.tail.test:7377\nENDPOINT=https://host1.tail.test/agent-company\n";
    assert!(!enabled(local, ""));
    let remote = local.replace(
        "OVERLORD=http://127.0.0.1:9",
        "OVERLORD=https://main.tail.test:7378",
    );
    assert!(enabled(&remote, ""));
}

#[test]
fn explicit_zero_no_terminals_still_requires_the_contract() {
    let settings = "AC_NO_TERMINALS=0\n";
    assert!(enabled(settings, ""));
    let error = load(
        "https://main.tail.test/agent-company",
        settings,
        "",
        false,
        &BTreeMap::new(),
    )
    .unwrap_err();
    assert_eq!(error.failure, Failure::Mismatch);
}

#[test]
fn empty_or_truncated_settings_do_not_disable_the_terminal_gate() {
    assert!(enabled("", ""));
    assert!(enabled("STORE=/store\n", ""));
    assert!(enabled("AC_OVERLORD_PAGE=\n", "OVERLORD_HOSTS=\n"));
}
