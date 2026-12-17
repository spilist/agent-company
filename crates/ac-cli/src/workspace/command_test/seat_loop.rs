use super::Workspace;
use super::delivery::worker::{STARTER, register_starter};
use serde_json::{Value, json};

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
fn only_the_commander_sets_the_seat_switch_and_skip_list() {
    let w = Workspace::new();
    assert_eq!(setting(&w, "seat_loop_enabled"), 0);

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

    w.apply(
        "seat-on",
        "commander",
        json!({"operation":"seat_loop","enabled":true,"skip":["muse"],"reason":"Turn it on and skip Muse","expected":0}),
    );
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
}

#[path = "machine_facts.rs"]
mod machine_facts;

#[path = "peer_pull.rs"]
mod peer_pull;

#[path = "peer_start.rs"]
#[rustfmt::skip]
mod peer_start;
