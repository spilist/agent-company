use super::{FakeApi, answer, cli, question, seed_vault, started, wait_for_acl, wait_until};
use serde_json::{Value, json};
use std::{io::Write, process::Command, process::Stdio};

#[test]
fn post_412_lost_response_and_service_url_cli_recovery() {
    let api = FakeApi::start(json!({"acls": [], "hosts": {"seed": "100.64.0.8"}}));
    let w = started(&api);
    let cred = w.credential("commander");
    let cred = cred.to_str().unwrap();
    let thread = "ws-request-task";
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
    let service = cli(
        &w,
        &api,
        &[
            "tailscale",
            "service",
            "propose",
            &w.endpoint,
            cred,
            thread,
            "svc:relay",
            "10001",
            "example.com",
        ],
    );
    assert!(
        service.status.success(),
        "{}",
        String::from_utf8_lossy(&service.stderr)
    );
    let service_json: Value = serde_json::from_slice(&service.stdout).unwrap();
    assert_eq!(service_json["url"], "https://relay.example.com:10001/mcp");
    let service_q = question(&w, service_json["question"].as_str().unwrap());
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
    answer(&w, service_json["question"].as_str().unwrap(), "나중에");

    seed_vault(&w);
    let proposed = cli(
        &w,
        &api,
        &[
            "tailscale",
            "acl",
            "propose",
            &w.endpoint,
            cred,
            thread,
            "tag:grokbot",
            "svc:ac",
            "10000",
        ],
    );
    assert!(
        proposed.status.success(),
        "{}",
        String::from_utf8_lossy(&proposed.stderr)
    );
    let first: Value = serde_json::from_slice(&proposed.stdout).unwrap();
    let first_id = first["question"].as_str().unwrap().to_owned();
    api.conflict_next_post();
    answer(&w, &first_id, "적용");
    assert!(wait_until(|| {
        w.show()["questions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|q| q["thread"] == thread && q["current"] == true && q["id"] != first_id)
    }));
    let second_id = w.show()["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["thread"] == thread && q["current"] == true)
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let after_412 = api.policy();
    assert_eq!(after_412["hosts"]["later"], "100.64.0.10");
    assert_eq!(after_412["hosts"]["seed"], "100.64.0.8");
    assert!(after_412.get("grants").is_none());
    answer(&w, &second_id, "적용");
    wait_for_acl(&w, &api, thread, 1, 10000, "적용했습니다");
    let after_apply = api.policy();
    assert_eq!(after_apply["hosts"]["later"], "100.64.0.10");
    assert_eq!(after_apply["grants"][0]["ip"], json!(["tcp:10000"]));
    assert_eq!(api.post_successes(), 1);

    let proposed = cli(
        &w,
        &api,
        &[
            "tailscale",
            "acl",
            "propose",
            &w.endpoint,
            cred,
            thread,
            "tag:grokbot",
            "svc:ac",
            "10001",
        ],
    );
    assert!(
        proposed.status.success(),
        "{}",
        String::from_utf8_lossy(&proposed.stderr)
    );
    let third: Value = serde_json::from_slice(&proposed.stdout).unwrap();
    let third_id = third["question"].as_str().unwrap().to_owned();
    api.lose_next_post();
    answer(&w, &third_id, "적용");
    wait_for_acl(&w, &api, thread, 2, 10001, "이미 적용되어");
    assert_eq!(api.post_successes(), 2);
    let after_lost = api.policy();
    assert_eq!(after_lost["hosts"]["seed"], "100.64.0.8");
    let grant = |port: &str| json!({"src": ["tag:grokbot"], "dst": ["svc:ac"], "ip": [port]});
    assert_eq!(
        after_lost["grants"],
        json!([grant("tcp:10000"), grant("tcp:10001")])
    );
    assert!(w.show()["comments"].as_array().unwrap().iter().all(|c| {
        !c["body"]
            .as_str()
            .unwrap_or_default()
            .contains("이전 갱신이 적용됐을 수 있으니")
    }));
    let stderr = std::fs::read_to_string(w.directory.path().join("server.stderr")).unwrap();
    assert!(!stderr.contains("fixture-secret-123"));
    assert!(!stderr.contains("fixture-token"));
}

#[test]
fn rejected_oauth_credentials_open_a_repair_card_with_vault_recipe() {
    let api = FakeApi::start(json!({"acls": []}));
    let w = started(&api);
    let mut child = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["vault", "import", "ac", "tailscale"])
        .env("HOME", w.directory.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"TAILSCALE_OAUTH_CLIENT_ID=wrong\nTAILSCALE_OAUTH_CLIENT_SECRET=wrong\n")
        .unwrap();
    assert!(child.wait_with_output().unwrap().status.success());
    let cred = w.credential("commander");
    let cred = cred.to_str().unwrap();
    let out = cli(
        &w,
        &api,
        &[
            "tailscale",
            "acl",
            "propose",
            &w.endpoint,
            cred,
            "ws-request-task",
            "tag:grokbot",
            "svc:ac",
            "10000",
        ],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let opened: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(opened["state"], "needs_oauth");
    let card = question(&w, opened["question"].as_str().unwrap());
    let grounds = card["grounds"].as_str().unwrap();
    assert!(grounds.contains("HTTP 401"));
    assert!(grounds.contains("read -rsp"));
    assert!(grounds.contains("ac vault import ac tailscale"));
    assert_eq!(api.oauth_count(), 1);
    assert_eq!(api.auth_count(), 0);
}
