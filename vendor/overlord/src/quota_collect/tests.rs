use super::claude::claude_with;
use super::codex::parse_codex_result;
use super::google::{google, parse_google_payload, signed_in_email};
use super::*;

#[test]
fn sha256_and_identity_match_standard_vectors() {
    // NIST SHA-256("abc") = ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad
    assert_eq!(identity("codex", "abc"), "codex:ba7816bf8f01cfea4141");
}

#[test]
fn epoch_parses_iso_fractional_seconds_offsets_and_rejects_bool() {
    assert_eq!(epoch(&json!(true)), None);
    assert_eq!(epoch(&json!(1800000000)), Some(1800000000));
    assert_eq!(
        epoch(&json!("2026-12-05T12:00:00.5z")),
        epoch(&json!("2026-12-05T12:00:00.500000+00:00"))
    );
    assert_eq!(
        epoch(&json!("2026-12-05T12:00:00.123456789Z")),
        epoch(&json!("2026-12-05T12:00:00Z"))
    );
    assert_eq!(
        epoch(&json!("2026-12-05T21:00:00+09:00")),
        epoch(&json!("2026-12-05T12:00:00Z"))
    );
    assert_eq!(epoch(&json!("2026-12-05T12:00:00+한a")), None);
    assert_eq!(epoch(&json!("2026-12-05T12:00:00++9:+0")), None);
    assert_eq!(window("5h", None, &Value::Null), None);
}

#[test]
fn codex_normalizes_and_redacts_credentials() {
    let mut codex_out = new_account("codex", "account-private", 1000);
    let result = json!({
        "rateLimitsByLimitId": {
            "codex": { "primary": { "usedPercent": 91, "windowDurationMins": 10080, "resetsAt": 1800000000 } }
        },
        "rateLimitResetCredits": {
            "availableCount": 2,
            "credits": [
                { "status": "available", "expiresAt": 1800000020 },
                { "status": "available", "expiresAt": 1800000010 },
            ]
        }
    });
    parse_codex_result(&mut codex_out, &result);
    assert_eq!(
        codex_out["windows"],
        json!([{"label": "7d", "remaining": 9.0, "resets_at": 1800000000}])
    );
    assert_eq!(codex_out["banked"], json!(2));
    assert_eq!(codex_out["banked_expires_at"], json!(1800000010));
    assert_eq!(codex_out["banked_expiries"], json!([1800000010, 1800000020]));
    assert!(!codex_out.to_string().contains("account-private"));
}

#[test]
fn google_status_identity_vector_matches_ac() {
    assert_eq!(
        signed_in_email("noise\nSigned in as account-private (Google OAuth).\n").as_deref(),
        Some("account-private")
    );
    assert_eq!(signed_in_email("Error: not signed in\n"), None);
    let account = new_account("google", "account-private", 1000);
    assert_eq!(account["id"], "google:1a40d318853e04e906f7");
}

#[test]
fn google_uses_the_gemini_group_once_for_the_one_point_six_payload() {
    let mut out = new_account("google", "account-private", 1000);
    let payload = json!({
        "command": {"name": "usage", "data": {"groups": [
            {"name": "Gemini Models", "buckets": [
                {"name": "Weekly Limit Remaining", "remaining_fraction": 0.98, "reset_time": "2026-12-25T21:42:00Z"},
                {"name": "Five Hour Limit Remaining", "remaining_fraction": 0.5, "reset_time": "2026-12-19T02:42:00Z"}
            ]},
            {"name": "Claude and GPT models", "buckets": [
                {"name": "Weekly Limit Remaining", "remaining_fraction": 0.1, "reset_time": "2026-12-25T21:42:00Z"},
                {"name": "Five Hour Limit Remaining", "remaining_fraction": 0.2, "reset_time": "2026-12-19T02:42:00Z"}
            ]}
        ]}}
    });
    parse_google_payload(&mut out, &payload);
    let windows = out["windows"].as_array().unwrap();
    assert_eq!(windows.len(), 2);
    assert_eq!(windows[0]["label"], "7d");
    assert_eq!(windows[0]["remaining"].as_f64().unwrap().round(), 98.0);
    assert_eq!(windows[1]["label"], "5h");
    assert_eq!(windows[1]["remaining"].as_f64().unwrap().round(), 50.0);
    assert_eq!(
        out["other_windows"][0]["remaining"].as_f64().unwrap().round(),
        10.0
    );
    assert_eq!(out["error"], Value::Null);
    assert!(!out.to_string().contains("account-private"));
    let mut other = |buckets: Value| {
        let mut payload = payload.clone();
        payload["command"]["data"]["groups"][1]["buckets"] = buckets;
        parse_google_payload(&mut out, &payload);
        out["other_windows"].clone()
    };
    let empty = |name: &str| json!({"name": name, "remaining_fraction": 0, "reset_time": null});
    let spent = other(json!([
        empty("Weekly Limit Remaining"),
        empty("Five Hour Limit Remaining")
    ]));
    assert_eq!(spent.as_array().unwrap().len(), 2);
    assert_eq!(other(json!([empty("Weekly Limit Remaining")])), json!([]));
    let groups = payload["command"]["data"]["groups"].as_array().unwrap();
    for (listed, expected) in [
        (vec![&groups[0]], Value::Null),
        (vec![&groups[0], &groups[1], &groups[1]], json!([])),
    ] {
        let mut payload = payload.clone();
        payload["command"]["data"]["groups"] = json!(listed);
        parse_google_payload(&mut out, &payload);
        assert_eq!(out["other_windows"], expected);
    }
}

#[test]
fn google_requires_one_identifiable_gemini_group() {
    let group = |name: &str, fraction: f64| {
        json!({"name":name,"buckets":[
            {"name":"Weekly Limit Remaining","remaining_fraction":fraction,"reset_time":1800000000},
            {"name":"Five Hour Limit Remaining","remaining_fraction":fraction,"reset_time":1800000600}
        ]})
    };
    let gemini = group("Gemini Models", 0.25);
    let other = group("Claude and GPT models", 0.86);
    let similar = group("Non-Gemini Models", 0.86);
    let unknown = json!({"buckets":gemini["buckets"]});
    let mut duplicate = gemini.clone();
    duplicate["buckets"]
        .as_array_mut()
        .unwrap()
        .push(group("Gemini Models", 0.0)["buckets"][0].clone());
    let mut partial = gemini.clone();
    partial["buckets"].as_array_mut().unwrap().pop();
    let mut bad_reset = gemini.clone();
    bad_reset["buckets"][0]["reset_time"] = json!("invalid");
    let read = |groups: Value| {
        let mut out = new_account("google", "account-private", 1000);
        parse_google_payload(&mut out, &json!({"command":{"data":{"groups":groups}}}));
        out
    };
    for groups in [
        other.clone(),
        json!([other]),
        json!([other, group("GPT Models", 0.86)]),
        json!([gemini, group("Gemini Models", 0.86)]),
        json!([similar, other]),
        json!([unknown]),
        unknown,
        duplicate,
        partial,
        bad_reset,
        group("Gemini Models", 1.01),
        group("Gemini Models", -0.1),
    ] {
        let out = read(groups);
        assert_eq!(out["windows"], json!([]));
        assert_eq!(out["error"], "usage unavailable");
        assert!(out.get("gemini").is_none());
    }
    for groups in [json!([similar, gemini]), json!([gemini]), gemini] {
        let out = read(groups);
        assert!(out["error"].is_null());
        assert_eq!(out["windows"].as_array().unwrap().len(), 2);
        assert_eq!(out["windows"][0]["remaining"], 25.0);
    }
}

#[test]
fn google_normalizes_and_redacts_credentials() {
    let mut google_out = new_account("google", "private@example.com", 1000);
    let payload = json!({
        "command": {
            "data": {
                "groups": {
                    "name": "Gemini Models",
                    "buckets": [{
                        "display_name": "Weekly Limit Remaining",
                        "remaining_fraction": 0.98,
                        "reset_time": 1800000000,
                    }, {
                        "display_name": "Five Hour Limit Remaining",
                        "remaining_fraction": 0.25,
                        "reset_time": 1800000600,
                    }]
                }
            }
        }
    });
    parse_google_payload(&mut google_out, &payload);
    assert_eq!(google_out["windows"][0]["label"], "7d");
    assert_eq!(google_out["windows"][0]["remaining"].as_f64().unwrap().round(), 98.0);
    assert!(!google_out.to_string().contains("private@example.com"));
}

#[test]
fn google_status_failure_never_runs_usage_under_a_different_legacy_account() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("overlord-google-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let bin = dir.join(".local/bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(dir.join(".gemini")).unwrap();
    let script = concat!(
        "#!",
        "/bin/sh\necho \"$HOME|$PATH|$AGY_CLI_FORCE_FILE_TOKEN_STORAGE\" >> \"$HOME/marks\"\n",
        "if [ \"$1 $2\" = \"login --status\" ]; then\n",
        "  if [ -f \"$HOME/signed\" ]; then printf 'Signed in as account-private (Google OAuth).\\n'; exit 0; fi\n",
        "  if [ -f \"$HOME/garbled\" ]; then printf 'not a signed-in status\\n'; exit 0; fi\n",
        "  if [ -f \"$HOME/status2\" ]; then exit 2; fi\n",
        "  exit 1\nfi\n",
        "if [ \"$1 $2\" = \"usage --json\" ]; then\n",
        "  echo usage >> \"$HOME/usage-calls\"\n",
        "  echo '{\"command\":{\"name\":\"usage\",\"data\":{\"groups\":[{\"name\":\"Gemini Models\",\"buckets\":[{\"name\":\"Weekly Limit Remaining\",\"remaining_fraction\":0.9,\"reset_time\":1800000000},{\"name\":\"Five Hour Limit Remaining\",\"remaining_fraction\":0.8,\"reset_time\":1800000600}]},{\"name\":\"Claude and GPT models\",\"buckets\":[{\"name\":\"Weekly Limit Remaining\",\"remaining_fraction\":0.1}]}]}}}'\n",
        "  exit 0\nfi\nexit 2\n"
    );
    let agy = bin.join("agy");
    std::fs::write(&agy, script).unwrap();
    std::fs::set_permissions(&agy, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(
        dir.join(".gemini/google_accounts.json"),
        r#"{"active":"account-legacy"}"#,
    )
    .unwrap();
    std::fs::write(dir.join("signed"), "").unwrap();
    let env = Env {
        home: dir.clone(),
        pi_home: dir.join(".pi/agent"),
        codex_home: dir.join(".codex"),
        claude_config_dir: None,
        path_env: bin.display().to_string(),
        now_ms: 1000,
    };
    let out = google(&env).unwrap();
    assert_eq!(out["id"], "google:1a40d318853e04e906f7");
    assert_eq!(out["windows"].as_array().unwrap().len(), 2);
    assert_eq!(out["windows"][0]["label"], "7d");
    assert_eq!(out["windows"][1]["label"], "5h");
    assert!(out["error"].is_null());
    assert!(!out.to_string().contains("account-private"));
    assert!(!out.to_string().contains("account-legacy"));
    assert_eq!(std::fs::read_to_string(dir.join("usage-calls")).unwrap(), "usage\n");
    let marks = std::fs::read_to_string(dir.join("marks")).unwrap();
    assert!(marks.lines().all(|line| {
        let mut parts = line.split('|');
        parts.next() == Some(dir.to_str().unwrap())
            && parts.next().is_some_and(|path| path == bin.display().to_string())
            && parts.next() == Some("1")
    }));
    std::fs::remove_file(dir.join("signed")).unwrap();
    std::fs::remove_file(dir.join("usage-calls")).unwrap();
    let legacy_id = new_account("google", "account-legacy", 1000)["id"].clone();
    for trigger in ["", "garbled", "status2"] {
        if !trigger.is_empty() {
            std::fs::write(dir.join(trigger), "").unwrap();
        }
        let unreadable = google(&env).unwrap();
        assert_eq!(unreadable["id"], legacy_id);
        assert_eq!(unreadable["windows"], json!([]));
        assert_eq!(unreadable["error"], "usage unavailable");
        assert!(!unreadable.to_string().contains("account-legacy"));
        assert!(!unreadable.to_string().contains("account-private"));
        assert!(!dir.join("usage-calls").exists());
        if !trigger.is_empty() {
            std::fs::remove_file(dir.join(trigger)).unwrap();
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn google_usage_is_attributed_only_when_post_usage_status_matches_and_recovers() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("overlord-google-account-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let bin = dir.join(".local/bin");
    std::fs::create_dir_all(&bin).unwrap();
    let script = concat!(
        "#!",
        "/bin/sh\n",
        "if [ \"$1 $2\" = \"login --status\" ]; then\n",
        "  echo status >> \"$HOME/status-calls\"\n",
        "  if [ -f \"$HOME/status-fail\" ]; then printf 'TOKEN_SECRET_DO_NOT_LEAK\\n' >&2; exit 2; fi\n",
        "  if [ -f \"$HOME/account\" ]; then printf 'Signed in as %s (Google OAuth).\\n' \"$(cat \"$HOME/account\")\"; exit 0; fi\n",
        "  exit 1\n",
        "fi\n",
        "if [ \"$1 $2\" = \"usage --json\" ]; then\n",
        "  echo usage >> \"$HOME/usage-calls\"\n",
        "  if [ -f \"$HOME/usage-fail\" ]; then printf 'TOKEN_SECRET_DO_NOT_LEAK\\n' >&2; exit 1; fi\n",
        "  cat \"$HOME/usage.json\"\n",
        "  if [ -f \"$HOME/switch\" ]; then cp \"$HOME/switch\" \"$HOME/account\"; fi\n",
        "  if [ -f \"$HOME/remove\" ]; then rm -f \"$HOME/account\"; fi\n",
        "  if [ -f \"$HOME/fail-after\" ]; then touch \"$HOME/status-fail\"; fi\n",
        "  exit 0\n",
        "fi\n",
        "exit 2\n"
    );
    let agy = bin.join("agy");
    std::fs::write(&agy, script).unwrap();
    std::fs::set_permissions(&agy, std::fs::Permissions::from_mode(0o755)).unwrap();
    let env = Env {
        home: dir.clone(),
        pi_home: dir.join(".pi/agent"),
        codex_home: dir.join(".codex"),
        claude_config_dir: None,
        path_env: format!("{}:/usr/bin:/bin", bin.display()),
        now_ms: 1000,
    };
    let payload = |fraction: f64| {
        json!({
            "command": {"name": "usage", "data": {"groups": [
                {"name": "Gemini Models", "buckets": [
                    {"name": "Weekly Limit Remaining", "remaining_fraction": fraction, "reset_time": 1800000000},
                    {"name": "Five Hour Limit Remaining", "remaining_fraction": fraction, "reset_time": 1800000600}
                ]}
            ]}}
        })
    };
    let reset_calls = || {
        let _ = std::fs::remove_file(dir.join("status-calls"));
        let _ = std::fs::remove_file(dir.join("usage-calls"));
    };
    let call_count = |name: &str| {
        std::fs::read_to_string(dir.join(name))
            .map(|s| s.lines().count())
            .unwrap_or(0)
    };
    let hide = |out: &Value| {
        let text = out.to_string();
        assert!(!text.contains("account-alpha"), "{text}");
        assert!(!text.contains("account-beta"), "{text}");
        assert!(!text.contains("TOKEN_SECRET_DO_NOT_LEAK"), "{text}");
    };
    let alpha = new_account("google", "account-alpha", 1000)["id"].clone();
    let beta = new_account("google", "account-beta", 1000)["id"].clone();

    std::fs::write(dir.join("account"), "account-alpha").unwrap();
    std::fs::write(dir.join("usage.json"), payload(0.25).to_string()).unwrap();
    reset_calls();
    let out = google(&env).unwrap();
    assert_eq!(out["id"], alpha);
    assert_eq!(out["windows"].as_array().unwrap().len(), 2);
    assert_eq!(out["gemini"], true);
    assert_eq!(out["windows"][0]["remaining"].as_f64().unwrap().round(), 25.0);
    assert!(out["error"].is_null());
    assert_eq!(call_count("status-calls"), 2);
    assert_eq!(call_count("usage-calls"), 1);
    hide(&out);

    std::fs::write(dir.join("switch"), "account-beta").unwrap();
    std::fs::write(dir.join("usage.json"), payload(0.86).to_string()).unwrap();
    reset_calls();
    let out = google(&env).unwrap();
    assert_eq!(out["id"], alpha);
    assert_eq!(out["windows"], json!([]));
    assert_eq!(out["error"], "usage unavailable");
    assert!(out.get("gemini").is_none());
    assert_eq!(call_count("status-calls"), 2);
    assert_eq!(call_count("usage-calls"), 1);
    hide(&out);

    std::fs::remove_file(dir.join("switch")).unwrap();
    reset_calls();
    let out = google(&env).unwrap();
    assert_eq!(out["id"], beta);
    assert_eq!(out["windows"].as_array().unwrap().len(), 2);
    assert_eq!(out["gemini"], true);
    assert_eq!(out["windows"][0]["remaining"].as_f64().unwrap().round(), 86.0);
    assert!(out["error"].is_null());
    assert_eq!(call_count("status-calls"), 2);
    assert_eq!(call_count("usage-calls"), 1);
    hide(&out);

    std::fs::write(dir.join("account"), "account-alpha").unwrap();
    std::fs::write(dir.join("usage.json"), payload(0.25).to_string()).unwrap();
    std::fs::write(dir.join("remove"), "").unwrap();
    reset_calls();
    let out = google(&env).unwrap();
    assert_eq!(out["id"], alpha);
    assert_eq!(out["windows"], json!([]));
    assert_eq!(out["error"], "usage unavailable");
    assert!(out.get("gemini").is_none());
    assert_eq!(call_count("status-calls"), 2);
    hide(&out);
    std::fs::remove_file(dir.join("remove")).unwrap();
    std::fs::write(dir.join("account"), "account-alpha").unwrap();

    std::fs::write(dir.join("fail-after"), "").unwrap();
    reset_calls();
    let out = google(&env).unwrap();
    assert_eq!(out["id"], alpha);
    assert_eq!(out["windows"], json!([]));
    assert_eq!(out["error"], "usage unavailable");
    assert!(out.get("gemini").is_none());
    assert_eq!(call_count("status-calls"), 2);
    hide(&out);
    std::fs::remove_file(dir.join("fail-after")).unwrap();
    std::fs::remove_file(dir.join("status-fail")).unwrap();

    std::fs::write(dir.join("usage-fail"), "").unwrap();
    reset_calls();
    let out = google(&env).unwrap();
    assert_eq!(out["id"], alpha);
    assert_eq!(out["windows"], json!([]));
    assert_eq!(out["error"], "usage unavailable");
    assert!(out.get("gemini").is_none());
    assert_eq!(call_count("status-calls"), 1);
    assert_eq!(call_count("usage-calls"), 1);
    hide(&out);
    std::fs::remove_file(dir.join("usage-fail")).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

fn setup_expired_claude_fixture(dir: &Path, now_ms: u64) -> Env {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir.join(".overlord")).unwrap();
    std::fs::create_dir_all(dir.join(".pi/agent")).unwrap();
    let claude = json!({"oauthAccount": {"accountUuid": "acct-1"}});
    let captured = json!({
        "account_id": "acct-1",
        "updated_at": 1000,
        "rate_limits": { "five_hour": { "used_percentage": 90, "resets_at": 1 } }
    });
    let pi = json!({"anthropic": {"access": "tok"}});
    std::fs::write(dir.join(".claude.json"), claude.to_string()).unwrap();
    std::fs::write(dir.join(".overlord/claude-quotas.json"), captured.to_string()).unwrap();
    std::fs::write(dir.join(".pi/agent/auth.json"), pi.to_string()).unwrap();
    Env {
        home: dir.to_path_buf(),
        pi_home: dir.join(".pi/agent"),
        codex_home: dir.join(".codex"),
        claude_config_dir: None,
        path_env: String::new(),
        now_ms,
    }
}

#[test]
fn expired_claude_capture_falls_back_to_live_oauth() {
    let dir = std::env::temp_dir().join(format!("overlord-quota-collect-{}", std::process::id()));
    let now_ms = 1_700_000_000_000u64;
    let env = setup_expired_claude_fixture(&dir, now_ms);
    let live_usage = json!({ "five_hour": { "utilization": 15, "resets_at": now_ms / 1000 + 3600 } });
    let acct = claude_with(
        &env,
        |_| None,
        |tok| {
            assert_eq!(tok, "tok");
            Some(live_usage.clone())
        },
    )
    .unwrap();
    assert_eq!(acct["windows"].as_array().unwrap().len(), 1);
    assert_eq!(acct["windows"][0]["remaining"], 85.0);
    assert!(acct["error"].is_null());
    let _ = std::fs::remove_dir_all(&dir);
}
