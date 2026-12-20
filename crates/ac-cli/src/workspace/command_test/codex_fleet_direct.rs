use super::codex_fleet::{ac, entries, setup, start};
use super::*;
use std::fs;

#[test]
fn direct_named_codex_requires_enabled_entry_and_readable_account() {
    let (mut w, root, stand) = setup();
    entries(&root, true, false, false);
    w.start();
    seat_loop::ready_task(&w);
    stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"pid":77,"started":5,"cwd":root.join("slots/1")}),
    )]);
    let no_probe = || {
        let slots = ac(&root, &["slot", "list"]).output().unwrap();
        assert!(
            !String::from_utf8_lossy(&slots.stdout).contains("probe"),
            "a slot is held"
        );
    };
    fs::write(
        root.join("codex-home/auth.json"),
        json!({"tokens":{"account_id":"changed-account"}}).to_string(),
    )
    .unwrap();
    let mismatch = start(&root, &w, "codex");
    assert!(!mismatch.status.success(), "{mismatch:?}");
    assert!(
        String::from_utf8_lossy(&mismatch.stderr).contains("configured account or profile"),
        "{mismatch:?}"
    );
    assert!(stand.posts(201).is_empty());
    no_probe();

    fs::write(
        root.join("codex-home/auth.json"),
        json!({"tokens":{"account_id":"account-private"}}).to_string(),
    )
    .unwrap();
    fs::write(
        root.join("agents.json"),
        json!([{"name":"codex","agent":"codex","profile":"-","model":"model-default","account":"codex:1a40d318853e04e906f7","enabled":false}])
            .to_string(),
    )
    .unwrap();
    let disabled = start(&root, &w, "codex");
    assert!(!disabled.status.success(), "{disabled:?}");
    assert!(
        String::from_utf8_lossy(&disabled.stderr).contains("disabled"),
        "{disabled:?}"
    );
    assert!(stand.posts(201).is_empty());
    no_probe();
    w.stop();
}

#[test]
fn legacy_bare_codex_readable_account_change_stays_on_the_legacy_path() {
    let (mut w, root, stand) = setup();
    fs::write(
        root.join("agents.json"),
        json!([{"agent":"codex","account":"codex:1a40d318853e04e906f7","enabled":true}])
            .to_string(),
    )
    .unwrap();
    w.start();
    seat_loop::ready_task(&w);
    stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"pid":77,"started":5,"cwd":root.join("slots/1")}),
    )]);
    fs::write(
        root.join("codex-home/auth.json"),
        json!({"tokens":{"account_id":"changed-account"}}).to_string(),
    )
    .unwrap();
    let mut started = ac(&root, &["worker", "start"]);
    started
        .arg(&w.store)
        .arg(&w.endpoint)
        .arg(w.credential(STARTER))
        .args(["probe", TASK, "codex", "%1"])
        .env("AC_WORKER_PROFILE_CODEX", "-");
    let started = started.output().unwrap();
    assert!(started.status.success(), "{started:?}");
    let (_, record) = super::super::delivery::worker_helpers::worker_record(&stand, TASK);
    assert_eq!(record["agent"], "codex");
    assert_eq!(record["worker"], "codex");
    assert_ne!(
        record["account_binding"]["account"],
        "codex:1a40d318853e04e906f7"
    );
    w.stop();
}
