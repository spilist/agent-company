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
