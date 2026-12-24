use super::Workspace;
use super::delivery::worker::{AGENT, STARTER, git, register_starter};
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
    std::fs::write(root.join("resume-enabled"), "").unwrap();
    project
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
    let seeded = w.show()["seat"]["models"].clone();
    assert_eq!(seeded["claude"], json!(["sonnet"]));
    assert_eq!(
        seeded["agy"],
        json!(["claude-sonnet-5-6", "gemini-helium-high"])
    );
    assert_eq!(
        seeded["pi"],
        json!([
            "deepseek/deepseek-v4.1-flash-santa",
            "deepseek/deepseek-v4.1-flash-eco"
        ])
    );
    w.reject(
        "seat-bad-models",
        "commander",
        json!({"operation":"seat_loop","enabled":true,"skip":[],"models":{"agy":["neon"]},"reason":"Bad model","expected":0}),
    );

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
        json!({"operation":"seat_loop","enabled":true,"skip":["muse","codex@peer-1"],"models":{"claude":["opus","sonnet"],"agy":["gemini-helium-high"],"pi":["deepseek/test"]},"reason":"Turn it on and skip Muse","expected":0}),
    );
    assert_eq!(setting(&w, "seat_loop_skip_codex@peer-1"), 1);
    assert_eq!(w.show()["seat"]["skip"], json!(["codex@peer-1", "muse"]));
    assert_eq!(
        w.show()["seat"]["models"],
        json!({"claude":["opus","sonnet"],"agy":["gemini-helium-high"],"pi":["deepseek/test"]})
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
    assert_eq!(
        w.show()["seat"]["models"]["claude"],
        json!(["opus", "sonnet"])
    );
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

#[test]
fn opening_an_old_store_without_models_seeds_the_choice_once_and_keeps_a_later_one() {
    let mut w = Workspace::new();
    assert_eq!(
        w.show()["seat"]["models"]["pi"],
        json!([
            "deepseek/deepseek-v4.1-flash-santa",
            "deepseek/deepseek-v4.1-flash-eco"
        ])
    );
    w.apply(
        "models",
        "commander",
        json!({"operation":"seat_loop","enabled":false,"skip":[],"models":{"claude":["sonnet"],"agy":["gemini-helium-high"],"pi":["deepseek/kept"]},"reason":"Choose models","expected":0}),
    );
    w.stop();
    w.start();
    assert_eq!(w.show()["seat"]["models"]["pi"], json!(["deepseek/kept"]));
}

#[path = "machine_facts.rs"]
mod machine_facts;

#[path = "peer_start.rs"]
#[rustfmt::skip]
mod peer_start;
