use super::Workspace;
use super::delivery::worker::{AGENT, STARTER, git, register_starter};
use super::delivery::{Overlord, until};
use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;

pub(super) fn project(root: &std::path::Path) -> std::path::PathBuf {
    let project = root.join("project");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::create_dir_all(root.join("bin")).unwrap();
    git(&project, &["init", "--quiet"]);
    git(
        &project,
        &["commit", "--quiet", "--allow-empty", "--message", "First"],
    );
    std::fs::write(root.join("bin/codex"), AGENT).unwrap();
    std::fs::set_permissions(root.join("bin/codex"), PermissionsExt::from_mode(0o755)).unwrap();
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
    std::fs::write(root.join("seat-enabled"), "").unwrap();
    std::fs::write(root.join("resume-enabled"), "").unwrap();
    project
}

// Check the first changed board sample. Waiting for the expected reason hides bad ticks.
pub(super) fn held_after(w: &Workspace, stand: &Overlord, previous: &str, expected: &str) -> Value {
    until(expected, || {
        let view = w.show();
        assert!(
            !stand.requested_window(),
            "window requested despite {expected}"
        );
        let reason = view["seat"]["reason"].as_str()?;
        let decision = reason.split(" (at ").next().unwrap();
        if decision == previous {
            return None;
        }
        assert!(
            decision == expected
                || (expected == "skip_error" && decision.starts_with("skip_error: ")),
            "expected {expected}, saw {reason}"
        );
        Some(view)
    })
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
}

#[path = "machine_facts.rs"]
mod machine_facts;

#[path = "omitted_workers.rs"]
mod omitted_workers;

#[path = "pi_credits.rs"]
mod pi_credits;

#[path = "peer_pull.rs"]
mod peer_pull;

#[path = "peer_start.rs"]
#[rustfmt::skip]
mod peer_start;
