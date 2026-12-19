use super::*;

#[test]
fn watch_confirms_the_connected_read_after_a_tool_error() {
    let w = Workspace::new();
    let main = start(&w);
    w.apply("context", "worker-a", frame(&w, &main));
    create_work(&w, &main);
    let token = w.directory.path().join("watch.token");
    let served = serve(&w, &token, &main, "read");
    let address = served
        .url
        .trim_start_matches("http://")
        .trim_end_matches("/mcp");
    let ac = env!("CARGO_BIN_EXE_ac");
    let checks = w.directory.path().join("checks.json");
    fs::write(
        &checks,
        json!({"every_seconds":60,"valid_seconds":300,"settle_seconds":0,
        "checks":[{"subject":"Connector","notify_main_if_unowned":true,
        "command":[ac,"workspace","mcp-check",address,token,main]}]})
        .to_string(),
    )
    .unwrap();
    let watch = || {
        let out = Command::new(ac)
            .args(["workspace", "watch", &w.endpoint])
            .arg(w.credential("worker-a"))
            .arg(&checks)
            .arg("--once")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        w.show()["conditions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["subject"] == "Connector")
            .unwrap()
            .clone()
    };
    let key = w.credential("worker-b");
    let saved = fs::read(&key).unwrap();
    fs::write(&key, "invalid").unwrap();
    let failure = watch();
    assert_eq!(failure["level"], "attention");
    assert!(
        failure["summary"].as_str().unwrap().contains("tool error"),
        "{failure}"
    );
    assert!(
        w.show()["comments"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["body"].as_str().unwrap().contains("tool error"))
    );
    fs::write(&key, saved).unwrap();
    assert_eq!(watch()["level"], "ok");
    let (_, text) = call(
        &served.url,
        &fs::read_to_string(token).unwrap(),
        "status",
        json!({}),
    );
    let status: Value = serde_json::from_str(&text).unwrap();
    for field in ["frames", "interpretations"] {
        assert_eq!(status[field], w.show()[field]);
        assert!(!status[field].as_array().unwrap().is_empty());
    }
}
