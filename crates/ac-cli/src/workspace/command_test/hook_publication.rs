use super::{OWN, begun, bind_main, pane};
use serde_json::json;

fn command_status(w: &super::Workspace, key: &str, thread: &str) -> ureq::http::StatusCode {
    w.http
        .post(format!("{}/api/commands", w.endpoint))
        .header("Authorization", w.authorization("commander"))
        .send_json(json!({
            "key":key,
            "command":{"operation":"comment","thread":thread,"body":"Marker publication check."}
        }))
        .unwrap()
        .status()
}

#[test]
fn an_unpublishable_route_holds_only_its_thread_and_no_routes_at_all_keep_the_marker() {
    use sha2_10::{Digest, Sha256};
    let (mut w, _stand, good) = begun(
        "claude",
        vec![pane("%1", "claude", OWN, "working", json!({}))],
    );
    bind_main(&w);
    w.apply("second","commander",json!({"operation":"open","title":"Second","body":"Second body","requirements":"x","session":"worker-a","consumer":"commander"}));
    let held = "ws-second-task".to_owned();
    let runtime = w.directory.path().join("run/agent-company");
    let marker = runtime.join("pending").join(OWN);
    std::fs::write(&marker, "old-marker\n").unwrap();
    let (routes, aside) = (runtime.join("replies"), runtime.join("aside"));
    std::fs::rename(&routes, &aside).unwrap();
    std::fs::write(&routes, "not a directory").unwrap();
    let status = command_status(&w, "no-routes", &good);
    assert!(status.is_server_error(), "{status}");
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "old-marker\n");
    std::fs::remove_file(&routes).unwrap();
    std::fs::rename(&aside, &routes).unwrap();

    let name = format!("{:x}", Sha256::digest(w.endpoint.as_bytes()));
    let foreign = runtime.join("replies").join(&held).join(&name);
    let claim = format!("{}\n/other/credentials/worker-a.key\n", w.endpoint);
    std::fs::write(&foreign, &claim).unwrap();
    std::fs::write(&marker, "old-marker\n").unwrap();
    let status = command_status(&w, "beside-a-held-route", &good);
    assert!(status.is_success(), "{status}");
    let refreshed = std::fs::read_to_string(&marker).unwrap();
    assert!(refreshed.starts_with(&w.endpoint), "{refreshed}");

    assert_eq!(std::fs::read_to_string(&foreign).unwrap(), claim);

    let blocked = runtime.join("replies").join(&held);
    std::fs::remove_dir_all(&blocked).unwrap();
    std::fs::write(&blocked, "not a directory").unwrap();
    w.stop();
    w.start();
    let name = format!("{:x}", Sha256::digest(w.endpoint.as_bytes()));
    assert!(
        runtime.join("replies").join(&good).join(name).exists(),
        "startup publishes the healthy route beside the held one"
    );
    assert_eq!(
        std::fs::read_to_string(&blocked).unwrap(),
        "not a directory"
    );
    let log = std::fs::read_to_string(w.directory.path().join("server.stderr")).unwrap();
    let named = |line: &&str| line.contains("Held reply routes") && line.contains(&held);
    assert_eq!(log.lines().filter(named).count(), 1, "{log}");
}
