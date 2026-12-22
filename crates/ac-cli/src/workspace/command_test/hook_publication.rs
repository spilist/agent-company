use super::hook_fault::told;
use super::{OWN, begun, bind_main, hook_in, pane, said};
use serde_json::{Value, json};

fn command_status(w: &super::Workspace, key: &str, thread: &str) -> ureq::http::StatusCode {
    let credential = std::fs::read_to_string(w.credential("commander")).unwrap();
    w.http
        .post(format!("{}/api/commands", w.endpoint))
        .header("Authorization", format!("Bearer {}", credential.trim()))
        .send_json(json!({
            "key":key,
            "command":{"operation":"comment","thread":thread,"body":"Marker publication check."}
        }))
        .unwrap()
        .status()
}

#[test]
fn a_failed_route_publication_keeps_the_pending_marker() {
    let (w, _stand, thread) = begun(
        "claude",
        vec![pane("%1", "claude", OWN, "working", json!({}))],
    );
    bind_main(&w);
    let runtime = w.directory.path().join("run/agent-company");
    let marker = runtime.join("pending").join(OWN);
    std::fs::write(&marker, "old-marker\n").unwrap();
    std::fs::remove_dir_all(runtime.join("replies")).unwrap();
    std::fs::write(runtime.join("replies"), "not a directory").unwrap();
    let status = command_status(&w, "marker-publication", &thread);
    assert!(status.is_server_error(), "{status}");
    assert_eq!(
        std::fs::read_to_string(&marker).unwrap(),
        "old-marker\n",
        "failed route publication must leave the pending marker unchanged"
    );
}

#[test]
fn one_unpublishable_route_holds_only_its_thread_through_commands_and_a_restart() {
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
    let output = said(hook_in(
        &w,
        "Stop",
        json!({}),
        &w.directory.path().join("run"),
    ));
    let value: Value = serde_json::from_str(&output).unwrap();
    assert_eq!(value["decision"], "block", "{output}");
    let reason = value["reason"].as_str().unwrap();
    assert!(
        reason.contains(&format!("ac workspace reply --to {good} ")),
        "{reason}"
    );
    assert!(!reason.contains(&format!("reply --to {held} ")), "{reason}");
    assert!(told(&output).is_some_and(|m| m.contains(&held)), "{output}");
}
