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

#[path = "peer_pull.rs"]
mod peer_pull;

#[path = "peer_start.rs"]
#[rustfmt::skip]
mod peer_start;

#[test]
fn fit_carries_only_the_quota_clock_it_needs() {
    let mut w = Workspace::empty();
    w.start();
    let at = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
    let collected = at - 19 * 60_000;
    let reset = at + 60_000;
    let reading = |reset_at: Option<u64>| {
        json!({"profile":"recognized","observer":true,"configured":true,
        "quota":{"positive":true,"updated_at":collected,"reset_at":reset_at}})
    };
    let paid = reading(Some(reset));
    let mut free = paid.clone();
    free["free"] = json!(true);
    let mut listed = paid.clone();
    listed["route"] = json!({"profile":"pi","provider":"gate","readable":false,"listed":true});
    let mut fallback = free.clone();
    fallback["free_exhausted"] = json!(true);
    let mut disabled = paid.clone();
    disabled["configured"] = json!(false);
    let local = |codex: &Value| {
        std::fs::write(
            w.store.join("worker-local.json"),
            json!([{"host":"local","checked_at":at,
            "agents":{"codex":codex,"opencode":free,"pi":listed}},["peer"]])
            .to_string(),
        )
        .unwrap()
    };
    local(&paid);
    std::fs::write(
        w.store.join("worker-peers.json"),
        json!({"peer":{"host":"peer","checked_at":at,
        "agents":{"codex":reading(None),"opencode":fallback,"pi":disabled}}})
        .to_string(),
    )
    .unwrap();
    let basis = json!({"updated_at":collected,"reset_at":reset});
    let no_reset = json!({"updated_at":collected,"reset_at":null});
    let check = |view: &Value, i: usize, agent: &str, expected: &str, clock: Option<&Value>| {
        let machine = &view["seat"]["machines"][i];
        assert_eq!(machine["checked_at"], at);
        assert_eq!(machine["fresh"], true);
        let row = machine["agents"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["name"] == agent)
            .unwrap();
        assert_eq!(row["availability"], expected, "{i} {agent}");
        assert_eq!(row.get("quota_basis"), clock, "{i} {agent}");
        assert!(row.get("quota").is_none());
    };
    for scope in ["first", "board", "full"] {
        let view = w.show_in_view("commander", scope);
        check(&view, 0, "codex", "Fit", Some(&basis));
        check(&view, 0, "opencode", "Fit", None);
        check(&view, 0, "pi", "Fit", None);
        check(&view, 1, "codex", "Fit", Some(&no_reset));
        check(&view, 1, "opencode", "Fit", Some(&basis));
        check(
            &view,
            1,
            "pi",
            "Disabled, account mismatch or invalid model",
            None,
        );
    }
    let mut readable = listed.clone();
    readable["route"]["readable"] = json!(true);
    local(&readable);
    check(&w.show(), 0, "codex", "Fit", Some(&basis));
    let mut stale = paid;
    stale["quota"]["updated_at"] = json!(0);
    for expired in [reading(Some(at)), stale] {
        local(&expired);
        check(&w.show(), 0, "codex", "Quota expired", None);
    }
}
