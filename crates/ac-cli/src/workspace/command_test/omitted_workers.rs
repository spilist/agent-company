use super::Workspace;
use serde_json::json;
use std::fs;

fn now() -> u64 {
    std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64
}

#[test]
fn omitted_workers_are_quiet_and_follow_the_machine_switch() {
    let mut w = Workspace::empty();
    let at = now();
    let quota = json!({"positive":true,"updated_at":at,"reset_at":null});
    w.start();
    fs::write(
        w.store.join("worker-local.json"),
        json!([{"host":"fixture","checked_at":at,"agents":{
            "codex":{"profile":"recognized","observer":true,"configured":true,"off":true,"quota":quota},
            "claude":{"profile":"unverified","observer":false,"configured":false,"off":false,"quota":null},
            "pi":{"profile":"recognized","observer":true,"configured":true,"off":false,"quota":quota}
        }},["peer"]]).to_string(),
    )
    .unwrap();
    fs::write(
        w.store.join("worker-peers.json"),
        json!({"peer":{"host":"peer","checked_at":at,"agents":{
            "codex":{"profile":"recognized","observer":false,"configured":false,"quota":null}
        }}})
        .to_string(),
    )
    .unwrap();
    w.apply("skip","commander",json!({"operation":"seat_loop","enabled":false,"skip":["muse@fixture","opencode@peer"],"reason":"Fixture","expected":0}));
    let machines = w.show()["seat"]["machines"].clone();
    let agent = |host: &str, cli: &str| {
        machines
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["host"] == host)
            .unwrap()["agents"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["name"] == cli)
            .unwrap()
            .clone()
    };
    let codex = agent("fixture", "codex");
    assert_eq!(
        (codex["availability"].clone(), codex["off"].clone()),
        (json!("Off"), json!(true))
    );
    assert_eq!(codex["pickup"], "off");
    let claude = agent("fixture", "claude");
    assert_eq!(
        (claude["availability"].clone(), claude["off"].clone()),
        (json!("Login unverified"), json!(false))
    );
    let muse = agent("fixture", "muse");
    assert_eq!(
        (muse["availability"].clone(), muse["skipped"].clone()),
        (json!("Skipped"), json!(true))
    );
    let absent = agent("fixture", "opencode");
    assert_eq!(
        (
            absent["availability"].clone(),
            absent["off"].clone(),
            absent["skipped"].clone()
        ),
        (json!("No reading"), json!(false), json!(false))
    );
    let peer_skipped = agent("peer", "opencode");
    assert_eq!(
        (
            peer_skipped["availability"].clone(),
            peer_skipped["skipped"].clone()
        ),
        (json!("Skipped"), json!(true))
    );
    let peer_absent = agent("peer", "agy");
    assert_eq!(
        (
            peer_absent["availability"].clone(),
            peer_absent["skipped"].clone()
        ),
        (json!("No reading"), json!(false))
    );
    assert_eq!(agent("fixture", "pi")["availability"], "Fit");
    let old = agent("peer", "codex");
    assert_eq!(
        (old["off"].clone(), old["availability"].clone()),
        (
            json!(false),
            json!("Disabled, account mismatch or invalid model")
        )
    );
}
