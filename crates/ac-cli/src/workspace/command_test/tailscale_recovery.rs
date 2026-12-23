use super::*;

#[test]
fn post_412_lost_response_and_service_url_cli_recovery() {
    let api = FakeApi::start(json!({"acls": [], "hosts": {"seed": "100.64.0.8"}}));
    let w = started(&api);
    let url = cli(
        &w,
        &api,
        &["tailscale", "url", "svc:ac", "10000", "example.com"],
    );
    assert!(url.status.success());
    assert_eq!(
        String::from_utf8_lossy(&url.stdout).trim(),
        "https://ac.example.com:10000/mcp"
    );
    let remote = ["svc:relay", "10001", "example.com"];
    let service_json = printed(propose_on(&w, &api, THREAD, "service", &remote));
    assert_eq!(service_json["url"], "https://relay.example.com:10001/mcp");
    let service_q = question(&w, id_of(&service_json));
    let grounds = service_q["grounds"].as_str().unwrap();
    assert!(grounds.contains("--bg --service=svc:relay --https=10001"));
    assert!(grounds.contains("https://relay.example.com:10001/mcp"));
    for expected in [
        "AC_WORKSPACE_ENDPOINT",
        "AC_MCP_THREAD",
        "AC_MCP_MODE",
        "TOKEN_FILE",
        "workspace mcp-check",
        "EXPECTED_SESSION",
        "controller/journal",
    ] {
        assert!(grounds.contains(expected), "{expected}: {grounds}");
    }
    let mut previous = 0;
    for step in [
        "workspace mcp-check 127.0.0.1:4819",
        "tailscale serve --bg --service",
        "서비스 호스트로 승인",
        "serve drain svc:relay",
        "mcp-check https://relay.example.com:10001/mcp EXPECTED_TOKEN_FILE THREAD read|write EXPECTED_SESSION",
        "serve advertise svc:relay",
        "stop here",
        "wait for existing connections",
        "serve clear svc:relay",
        "tailscale serve --https=10001 --set-path /mcp off",
        "stop the old entry",
        "remove its token copy",
    ] {
        let position = grounds
            .find(step)
            .unwrap_or_else(|| panic!("missing {step}: {grounds}"));
        assert!(position > previous, "out of order {step}: {grounds}");
        previous = position;
    }
    answer(&w, id_of(&service_json), "나중에");

    seed_vault(&w);
    let first = propose(&w, &api, "10000");
    api.conflict_next_post();
    answer(&w, id_of(&first), "적용");
    let second = replacement(&w, id_of(&first));
    let after_412 = api.policy();
    assert_eq!(after_412["hosts"]["later"], "100.64.0.10");
    assert_eq!(after_412["hosts"]["seed"], "100.64.0.8");
    assert!(after_412.get("grants").is_none());
    answer(&w, &second, "적용");
    wait_for_acl(&w, &api, THREAD, 1, 10000, "적용했습니다");
    let after_apply = api.policy();
    assert_eq!(after_apply["hosts"]["later"], "100.64.0.10");
    assert_eq!(after_apply["grants"][0]["ip"], json!(["tcp:10000"]));
    assert_eq!(api.post_successes(), 1);

    let third = propose(&w, &api, "10001");
    api.lose_next_post();
    answer(&w, id_of(&third), "적용");
    wait_for_acl(&w, &api, THREAD, 2, 10001, "이미 적용되어");
    assert_eq!(api.post_successes(), 2);
    let after_lost = api.policy();
    assert_eq!(after_lost["hosts"]["seed"], "100.64.0.8");
    let grant = |port: &str| json!({"src": ["tag:grokbot"], "dst": ["svc:ac"], "ip": [port]});
    assert_eq!(
        after_lost["grants"],
        json!([grant("tcp:10000"), grant("tcp:10001")])
    );
    assert!(!noticed(&w, "이전 갱신이 적용됐을 수 있으니"));
    without_secrets(&server_log(&w));
}

#[test]
fn rejected_oauth_credentials_open_a_repair_card_with_vault_recipe() {
    let api = FakeApi::start(json!({"acls": []}));
    let w = started(&api);
    import_credentials(&w, "wrong", "wrong");
    let opened = propose(&w, &api, "10000");
    assert_eq!(opened["state"], "needs_oauth");
    let card = question(&w, id_of(&opened));
    let grounds = card["grounds"].as_str().unwrap();
    assert!(grounds.contains("HTTP 401"));
    assert!(grounds.contains("ac vault set ac tailscale"));
    assert_eq!(api.oauth_count(), 1);
    assert_eq!(api.auth_count(), 0);
}
