use super::Workspace;
use super::delivery::worker::{AGENT, STARTER, register_starter};
use crate::fixture::git;
use serde_json::{Value, json};

pub(super) fn project(root: &std::path::Path) -> std::path::PathBuf {
    let project = root.join("project");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::create_dir_all(root.join("bin")).unwrap();
    git(&project, &["init", "--quiet"]);
    git(
        &project,
        &["commit", "--quiet", "--allow-empty", "--message", "First"],
    );
    crate::fixture::executable::script(root.join("bin/codex"), AGENT);
    account(root, &project);
    std::fs::write(root.join("resume-enabled"), "").unwrap();
    project
}

pub(super) fn account(root: &std::path::Path, project: &std::path::Path) {
    std::fs::write(
        root.join("repositories.json"),
        json!({"ac": project}).to_string(),
    )
    .unwrap();
    std::fs::create_dir(root.join("codex-home")).unwrap();
    std::fs::write(
        root.join("codex-home/auth.json"),
        json!({"tokens":{"account_id":"account-private"}}).to_string(),
    )
    .unwrap();
    std::fs::write(
        root.join("agents.json"),
        json!([{"agent":"codex","account":"codex:1a40d318853e04e906f7","enabled":true}])
            .to_string(),
    )
    .unwrap();
}

pub(super) fn ready_task(w: &Workspace) {
    register_starter(w);
    w.apply(
        "request",
        "commander",
        json!({"operation":"open","title":"Seat work","body":"Take it.","requirements":"Reports.","consumer":"commander","session":null}),
    );
    let source = w.show()["comments"][0]["source"].clone();
    bind_main(w, source);
}

pub(super) fn bind_main(w: &Workspace, source: Value) {
    w.apply(
        "manage",
        "commander",
        json!({"operation":"grant","session":STARTER,"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source,"reason":"Main manages"}),
    );
    w.apply(
        "commission",
        "commander",
        json!({"operation":"commission","role":"main","sessions":[STARTER],"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source,"reason":"Main owns returned conversations"}),
    );
    w.apply(
        "bind",
        STARTER,
        json!({"operation":"bind","commission":"commission","generation":0,"session":STARTER,"reason":"Main is active","evidence":[{"reference":"fixture","observation":"Main is registered"}]}),
    );
}

pub(super) fn enable(w: &Workspace) {
    w.apply(
        "seat-on",
        "commander",
        json!({"operation":"seat_loop","enabled":true,"skip":[],"reason":"Turn it on","expected":0}),
    );
}

fn setting(w: &Workspace, key: &str) -> i64 {
    rusqlite::Connection::open(w.store.join("journal.sqlite3"))
        .unwrap()
        .query_row(
            "SELECT value FROM workspace_settings WHERE key=?1",
            [key],
            |r| r.get(0),
        )
        .unwrap_or(0)
}

#[test]
fn only_the_commander_sets_the_seat_switch_skips_and_models_and_a_restart_keeps_them() {
    let mut w = Workspace::new();
    assert_eq!(setting(&w, "seat_loop_enabled"), 0);
    for list in [json!(["gemini-neon"]), json!(["a", "b", "a"])] {
        w.reject(
            "seat-bad-models",
            "commander",
            json!({"operation":"seat_loop","enabled":true,"skip":[],"models":{"agy":list},"reason":"Bad model","expected":0}),
        );
    }

    w.reject(
        "seat-not-commander",
        "worker-a",
        json!({"operation":"seat_loop","enabled":true,"skip":[],"reason":"Turn it on"}),
    );
    w.reject(
        "seat-no-reason",
        "commander",
        json!({"operation":"seat_loop","enabled":true,"skip":[],"reason":"  "}),
    );
    w.reject(
        "seat-unknown-cli",
        "commander",
        json!({"operation":"seat_loop","enabled":true,"skip":["future-cli9"],"reason":"Skip"}),
    );
    w.reject(
        "seat-repeated-cli",
        "commander",
        json!({"operation":"seat_loop","enabled":true,"skip":["muse","muse"],"reason":"Skip"}),
    );

    // A host scope is CLI@HOST with a roster-shaped name, never beside the same CLI unscoped.
    for (index, skip) in [
        json!(["muse@"]),
        json!(["muse@a@b"]),
        json!(["muse@two words"]),
        json!(["future-cli9@peer-1"]),
        json!(["muse", "muse@peer-1"]),
    ]
    .into_iter()
    .enumerate()
    {
        w.reject(
            &format!("seat-bad-scope-{index}"),
            "commander",
            json!({"operation":"seat_loop","enabled":true,"skip":skip,"reason":"Skip","expected":0}),
        );
    }

    w.apply(
        "seat-on",
        "commander",
        json!({"operation":"seat_loop","enabled":true,"skip":["muse","codex@peer-1"],"reason":"Turn it on and skip Muse","expected":0}),
    );
    assert_eq!(setting(&w, "seat_loop_skip_codex@peer-1"), 1);
    assert_eq!(w.show()["seat"]["skip"], json!(["codex@peer-1", "muse"]));
    assert_eq!(setting(&w, "seat_loop_enabled"), 1);
    assert_eq!(setting(&w, "seat_loop_skip_muse"), 1);
    assert_eq!(setting(&w, "seat_loop_skip_opencode"), 0);
    assert_eq!(setting(&w, "seat_loop_version"), 1);

    w.apply(
        "seat-off",
        "commander",
        json!({"operation":"seat_loop","enabled":false,"skip":["muse"],"reason":"Turn it off","expected":1}),
    );
    assert_eq!(setting(&w, "seat_loop_enabled"), 0);
    assert_eq!(setting(&w, "seat_loop_skip_muse"), 1);
    w.apply(
        "seat-unskip",
        "commander",
        json!({"operation":"seat_loop","enabled":true,"skip":[],"reason":"Unskip","expected":2}),
    );
    assert_eq!(setting(&w, "seat_loop_enabled"), 1);
    assert_eq!(setting(&w, "seat_loop_skip_muse"), 0);
    assert_eq!(setting(&w, "seat_loop_version"), 3);

    w.reject(
        "seat-stale",
        "commander",
        json!({"operation":"seat_loop","enabled":false,"skip":["muse"],"reason":"Stale tab","expected":0}),
    );
    assert_eq!(setting(&w, "seat_loop_enabled"), 1);
    assert_eq!(setting(&w, "seat_loop_skip_muse"), 0);
    assert_eq!(setting(&w, "seat_loop_version"), 3);

    w.apply(
        "models",
        "commander",
        json!({"operation":"seat_loop","enabled":false,"skip":[],"models":{"claude":["opus","sonnet"],"agy":["gemini-helium-high"]},"reason":"Choose models","expected":3}),
    );
    w.stop();
    w.start();
    let models = w.show()["seat"]["models"].clone();
    assert_eq!(models["claude"], json!(["opus", "sonnet"]));
    assert_eq!(models["agy"], json!(["gemini-helium-high"]));
    assert_eq!(models["pi"], json!(["deepseek/deepseek-v4.1-flash-santa"]));
}

#[test]
fn route_intent_is_bounded_versioned_and_unknown_when_corrupt() {
    let mut w = Workspace::new();
    ready_task(&w);
    let command = |expected, edits| json!({"operation":"seat_loop","enabled":false,"skip":[],"route_intents":edits,"reason":"Manage route","expected":expected});
    let long_host = "x".repeat(257);
    let unsafe_host = "bad\0name";
    for (i, host) in [long_host.as_str(), unsafe_host, " padded", "line\nbreak"]
        .iter()
        .enumerate()
    {
        w.reject(
            &format!("route-unsupported-{i}"),
            "commander",
            command(0, json!({(*host):"paused"})),
        );
    }
    w.reject(
        "route-worker",
        "worker-a",
        command(0, json!({"peer_a":"paused"})),
    );
    w.reject(
        "route-main",
        STARTER,
        command(0, json!({"peer_a":"paused"})),
    );
    w.apply(
        "route-pause",
        "commander",
        command(0, json!({"peer_a":"paused"})),
    );
    assert_eq!(
        w.show()["seat"]["route_intents"]["peer_a"],
        json!({"paused":true,"revision":1})
    );
    // An old client omits the new field entirely; it must not change it.
    w.apply("old-client", "commander", json!({"operation":"seat_loop","enabled":false,"skip":[],"reason":"Unrelated","expected":1}));
    assert_eq!(w.show()["seat"]["route_intents"]["peer_a"]["revision"], 1);
    w.reject(
        "route-stale",
        "commander",
        command(1, json!({"peer_a":"active"})),
    );
    w.apply(
        "route-forget",
        "commander",
        command(2, json!({"peer_a":"forget"})),
    );
    assert!(w.show()["seat"]["route_intents"]["peer_a"].is_null());
    w.apply(
        "route-readd",
        "commander",
        command(3, json!({"peer_a":"paused"})),
    );
    assert_eq!(w.show()["seat"]["route_intents"]["peer_a"]["revision"], 3);
    let mut fifty = serde_json::Map::new();
    for n in 0..49 {
        let name = match n {
            2 => "prod.us".to_owned(),
            3 => "서울".to_owned(),
            _ => format!("route_{n}"),
        };
        fifty.insert(name, json!("paused"));
    }
    w.apply("route-fill", "commander", command(4, Value::Object(fifty)));
    w.reject(
        "route-overflow",
        "commander",
        command(5, json!({"one_more":"paused"})),
    );
    assert_eq!(
        w.show()["seat"]["route_intents"].as_object().unwrap().len(),
        50
    );
    w.apply(
        "route-replace",
        "commander",
        command(5, json!({"route_0":"forget","one_more":"paused"})),
    );
    assert_eq!(
        w.show()["seat"]["route_intents"].as_object().unwrap().len(),
        50
    );
    w.stop();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "UPDATE workspace_settings SET value=-1 WHERE key='seat_loop_route/peer_a'",
        [],
    )
    .unwrap();
    db.execute(
        "UPDATE workspace_settings SET key=?1 WHERE key='seat_loop_route/route_4'",
        [format!("seat_loop_route/{long_host}")],
    )
    .unwrap();
    db.execute(
        "UPDATE workspace_settings SET key=?1 WHERE key='seat_loop_route/route_5'",
        [format!("seat_loop_route/{unsafe_host}")],
    )
    .unwrap();
    drop(db);
    w.start();
    let reading = w.show()["seat"]["route_intents"].clone();
    assert!(reading["peer_a"].is_null());
    assert!(reading.get(&long_host).is_none());
    assert!(reading.get(unsafe_host).is_none());
    assert_ne!(setting(&w, &format!("seat_loop_route/{long_host}")), 0);
    assert_ne!(setting(&w, &format!("seat_loop_route/{unsafe_host}")), 0);
    let other = reading["one_more"].clone();
    assert_eq!(other["paused"], true);
    w.apply("old-client-corrupt", "commander", json!({"operation":"seat_loop","enabled":false,"skip":[],"reason":"Unrelated","expected":6}));
    let repair = command(7, json!({"peer_a":"paused"}));
    w.apply("route-repair", "commander", repair.clone());
    let repaired = w.show()["seat"]["route_intents"].clone();
    assert_eq!(repaired["peer_a"]["paused"], true);
    assert_eq!(repaired["one_more"], other);
    w.apply("route-repair", "commander", repair);
    assert_eq!(
        w.show()["seat"]["route_intents"]["peer_a"],
        repaired["peer_a"]
    );
    w.apply(
        "route-same",
        "commander",
        command(8, json!({"peer_a":"paused"})),
    );
    assert_eq!(
        w.show()["seat"]["route_intents"]["peer_a"],
        repaired["peer_a"]
    );
    let reconfirm = command(9, json!({"peer_a":"reconfirm_paused"}));
    w.apply("route-reconfirm", "commander", reconfirm.clone());
    let first_confirmation = w.show()["seat"]["route_intents"]["peer_a"].clone();
    w.apply("route-reconfirm", "commander", reconfirm);
    assert_eq!(
        w.show()["seat"]["route_intents"]["peer_a"],
        first_confirmation
    );
    assert_eq!(w.show()["seat"]["version"], 10);
    let confirmed = w.show()["seat"]["route_intents"].clone();
    assert!(
        confirmed["peer_a"]["revision"].as_u64().unwrap()
            > repaired["peer_a"]["revision"].as_u64().unwrap()
    );
    assert_eq!(confirmed["one_more"], other);
    w.stop();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute("UPDATE workspace_settings SET value=(SELECT value*2+3 FROM workspace_settings WHERE key='seat_loop_route_sequence') WHERE key='seat_loop_route/peer_a'", []).unwrap();
    db.execute(
        "UPDATE workspace_settings SET value=?1 WHERE key='seat_loop_route/route_1'",
        [i64::MIN],
    )
    .unwrap();
    drop(db);
    w.start();
    assert!(w.show()["seat"]["route_intents"]["peer_a"].is_null());
    assert!(w.show()["seat"]["route_intents"]["route_1"].is_null());
    w.apply(
        "route-other-change",
        "commander",
        command(10, json!({"one_more":"active"})),
    );
    assert!(w.show()["seat"]["route_intents"]["peer_a"].is_null());
    assert!(w.show()["seat"]["route_intents"]["route_1"].is_null());
    assert_eq!(
        w.show()["seat"]["route_intents"]["one_more"]["paused"],
        false
    );
    assert!(setting(&w, "seat_loop_route/peer_a") < 0);
    assert_eq!(setting(&w, "seat_loop_route/route_1"), i64::MIN);
    w.apply(
        "route-future-repair",
        "commander",
        command(11, json!({"peer_a":"paused"})),
    );
    assert_eq!(w.show()["seat"]["route_intents"]["peer_a"]["paused"], true);
    assert_eq!(
        w.show()["seat"]["route_intents"]["one_more"]["paused"],
        false
    );
    w.stop();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute("UPDATE workspace_settings SET value=(SELECT value FROM workspace_settings WHERE key='seat_loop_route/peer_a') WHERE key='seat_loop_route/one_more'", []).unwrap();
    drop(db);
    w.start();
    assert!(w.show()["seat"]["route_intents"]["peer_a"].is_null());
    assert!(w.show()["seat"]["route_intents"]["one_more"].is_null());
    w.reject(
        "route-partial-repair",
        "commander",
        command(12, json!({"peer_a":"paused"})),
    );
    w.apply(
        "route-joint-repair",
        "commander",
        command(12, json!({"peer_a":"paused","one_more":"paused"})),
    );
    assert_eq!(w.show()["seat"]["route_intents"]["peer_a"]["paused"], true);
    assert_eq!(
        w.show()["seat"]["route_intents"]["one_more"]["paused"],
        true
    );
    let first = w.command(
        "route-race-a",
        "commander",
        command(13, json!({"peer_a":"active"})),
    );
    let second = w.command(
        "route-race-b",
        "commander",
        command(13, json!({"peer_a":"paused"})),
    );
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
    let run = |mut process: std::process::Command, barrier: std::sync::Arc<std::sync::Barrier>| {
        std::thread::spawn(move || {
            barrier.wait();
            process.output().unwrap().status.success()
        })
    };
    let one = run(first, barrier.clone());
    let two = run(second, barrier);
    assert_ne!(
        one.join().unwrap(),
        two.join().unwrap(),
        "only one concurrent version may commit"
    );
    assert_eq!(w.show()["seat"]["version"], 14);
    w.stop();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "UPDATE workspace_settings SET value=-1 WHERE key='seat_loop_route_sequence'",
        [],
    )
    .unwrap();
    drop(db);
    w.start();
    assert!(w.show()["seat"]["route_intents"].is_null());
    w.reject(
        "route-bad-sequence",
        "commander",
        command(14, json!({"peer_a":"paused"})),
    );
    w.apply("old-client-bad-sequence", "commander", json!({"operation":"seat_loop","enabled":false,"skip":[],"reason":"Unrelated","expected":14}));
    assert!(w.show()["seat"]["route_intents"].is_null());
    w.stop();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "UPDATE workspace_settings SET value=?1 WHERE key='seat_loop_route_sequence'",
        [i64::MAX / 2 - 1],
    )
    .unwrap();
    drop(db);
    w.start();
    w.apply(
        "route-last-revision",
        "commander",
        command(15, json!({"peer_a":"reconfirm_active"})),
    );
    assert_eq!(setting(&w, "seat_loop_route/peer_a"), i64::MAX);
    w.reject(
        "route-sequence-overflow",
        "commander",
        command(16, json!({"peer_a":"paused"})),
    );
    assert_eq!(setting(&w, "seat_loop_route/peer_a"), i64::MAX);
    assert_eq!(setting(&w, "seat_loop_route_sequence"), i64::MAX / 2);
    assert_eq!(w.show()["seat"]["version"], 16);
}

#[path = "machine_facts.rs"]
mod machine_facts;

#[path = "peer_start.rs"]
#[rustfmt::skip]
mod peer_start;
