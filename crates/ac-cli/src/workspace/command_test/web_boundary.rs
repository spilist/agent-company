use super::Workspace;
use serde_json::json;

#[test]
fn http_authority_origin_and_static_path_boundaries() {
    let w = Workspace::new();
    let url = |route: &str| format!("{}{route}", w.endpoint);
    let status = |route: &str, key: &str| {
        let request = w.http.get(url(route));
        let request = request.header("Authorization", format!("Bearer {key}"));
        request.call().unwrap().status().as_u16()
    };
    let state = |key: &str| status("/api/state", key);
    let bare = |route: &str| w.http.get(url(route)).call().unwrap().status().as_u16();
    assert_eq!(bare("/api/state"), 401);
    for route in ["/commander.key", "/../../journal.sqlite3"] {
        assert_eq!(bare(route), 404, "{route}");
    }
    let data = json!({"key":"external", "command":{"operation":"register", "session":"external", "engine":"codex", "provider_session":"x", "label":"x"}});
    let post = |origin: Option<&str>, data: &serde_json::Value| {
        let mut request = w
            .http
            .post(url("/api/commands"))
            .header("Authorization", w.authorization("commander"));
        if let Some(origin) = origin {
            request = request.header("Origin", origin);
        }
        request.send_json(data).unwrap().status().as_u16()
    };
    assert_eq!(post(Some("https://foreign.test"), &data), 403);
    assert_eq!(post(None, &data), 200);
    assert_eq!(post(Some("https://workspace.test"), &data), 200);
    let mut named = data;
    named["actor"] = json!("controller");
    assert_eq!(post(Some("https://workspace.test"), &named), 422);
    assert_eq!(w.show()["sessions"].as_array().unwrap().len(), 3);

    let wrong = "0".repeat(64);
    for actor in ["commander", "worker-a"] {
        let file = w.credential(actor);
        let good = std::fs::read_to_string(&file).unwrap();
        let secret = good.trim().rsplit(':').next().unwrap();
        assert_eq!(secret.len(), 64);
        assert_eq!(state(good.trim()), 200);
        assert_eq!(state(&good.trim().replace(secret, &wrong)), 401);
        std::fs::write(&file, "").unwrap();
        assert_eq!(state(good.trim()), 503, "a damaged key file of {actor}");
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir(&file).unwrap();
        assert_eq!(state(good.trim()), 503, "an unreadable key file of {actor}");
        std::fs::remove_dir(&file).unwrap();
        let removed = if actor == "commander" { 503 } else { 401 };
        assert_eq!(state(good.trim()), removed, "a missing key file of {actor}");
        std::fs::write(&file, &good).unwrap();
        assert_eq!(state(good.trim()), 200);
        for route in ["/api/sidebar", "/api/quotas"] {
            let refused = status(route, good.trim()) == 403;
            assert_eq!(refused, actor == "worker-a", "{actor} {route}");
        }
    }
    for never in [&format!("nobody:{wrong}"), "short", ""] {
        assert_eq!(state(never), 401);
    }
}
