use super::Workspace;
use serde_json::json;

#[test]
fn http_authority_origin_and_static_path_boundaries() {
    let w = Workspace::new();
    let key = std::fs::read_to_string(w.credential("commander")).unwrap();
    assert_eq!(key.trim().len(), 64);
    let authorization = format!("Bearer {}", key.trim());
    let http = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .new_agent();
    let url = |route: &str| format!("{}{route}", w.endpoint);
    assert_eq!(
        http.get(url("/api/state"))
            .call()
            .unwrap()
            .status()
            .as_u16(),
        401
    );
    assert_eq!(
        http.get(url("/api/state"))
            .header("Authorization", &authorization)
            .call()
            .unwrap()
            .status()
            .as_u16(),
        200
    );
    let data = json!({"key":"external", "command":{"operation":"register", "session":"external", "engine":"codex", "provider_session":"x", "label":"x"}});
    let post = |origin: Option<&str>, data: &serde_json::Value| {
        let request = http
            .post(url("/api/commands"))
            .header("Authorization", &authorization);
        let request = if let Some(origin) = origin {
            request.header("Origin", origin)
        } else {
            request
        };
        request.send_json(data).unwrap().status().as_u16()
    };
    assert_eq!(post(Some("https://foreign.test"), &data), 403);
    assert_eq!(post(None, &data), 200);
    assert_eq!(post(Some("https://workspace.test"), &data), 200);
    let mut named = data;
    named["actor"] = json!("controller");
    assert_eq!(post(Some("https://workspace.test"), &named), 422);
    for route in ["/commander.key", "/../../journal.sqlite3"] {
        assert_eq!(
            http.get(url(route)).call().unwrap().status().as_u16(),
            404,
            "{route}"
        );
    }
    assert_eq!(w.show()["sessions"].as_array().unwrap().len(), 3);
}

#[test]
fn a_key_is_refused_only_when_it_is_wrong_and_not_when_it_cannot_be_read() {
    let w = Workspace::new();
    w.apply("one", "commander", json!({"operation":"register","session":"one","engine":"codex","provider_session":"one-native","label":"One"}));
    let http = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .new_agent();
    let state = |key: &str| {
        let request = http.get(format!("{}/api/state", w.endpoint));
        let request = request.header("Authorization", format!("Bearer {key}"));
        request.call().unwrap().status().as_u16()
    };
    let wrong = "0".repeat(64);
    let session = w.credential("one");
    std::fs::create_dir_all(session.parent().unwrap()).unwrap();
    std::fs::write(session, format!("one:{}", "1".repeat(64))).unwrap();
    for actor in ["commander", "one"] {
        let file = w.credential(actor);
        let good = std::fs::read_to_string(&file).unwrap();
        assert_eq!(state(&good), 200);
        assert_eq!(
            state(&good.replace(good.rsplit(':').next().unwrap(), &wrong)),
            401
        );
        std::fs::write(&file, "").unwrap();
        assert_eq!(state(&good), 503, "a damaged key file of {actor}");
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir(&file).unwrap();
        assert_eq!(state(&good), 503, "an unreadable key file of {actor}");
        std::fs::remove_dir(&file).unwrap();
        let removed = if actor == "commander" { 503 } else { 401 };
        assert_eq!(state(&good), removed, "a missing key file of {actor}");
        std::fs::write(&file, &good).unwrap();
        assert_eq!(state(&good), 200);
    }
    for never in [format!("nobody:{wrong}"), "short".into(), String::new()] {
        assert_eq!(state(&never), 401);
    }
}
