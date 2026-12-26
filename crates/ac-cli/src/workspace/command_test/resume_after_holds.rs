use super::*;
use sha2::{Digest, Sha256};

#[test]
fn an_earlier_hold_outranks_a_later_prose_or_uncertain_wait_until_it_is_accepted() {
    let w = Workspace::new();
    let p = pair(&w);
    let (composer, draft) = (p.composer.as_str(), p.draft.as_str());
    w.apply(
        "draft-wait",
        "worker-a",
        wait(&w, draft, &p.draft_sortie, json!([composer]), false),
    );
    w.apply(
        "prose-rewait",
        "worker-a",
        wait(&w, draft, &p.draft_sortie, json!(null), false),
    );
    let step = format!("Waits for {composer} · Running");
    assert_eq!(standing(&w, draft), step);
    let row = goal_row(&w, draft);
    assert_eq!(
        row["why"],
        step.as_str(),
        "the earlier hold stays the reason: {row}"
    );
    company(&w, "standing-b", "worker-b");
    w.apply(
        "go-on",
        "commander",
        json!({"operation":"comment","thread":draft,"body":"Please continue"}),
    );
    let restart = json!({"operation":"assign","thread":draft,"generation":thread(&w,draft)["generation"],"expected":expected(&w,draft),"session":"worker-b","reason":"Resume after answer","resume_report":"ws-prose-rewait","resume_trigger":"go-on"});
    refuse(
        &w,
        "message-restart",
        "worker-a",
        restart,
        "Waiting report or restart trigger changed",
    );
    w.apply(
        "draft-unsure",
        "worker-a",
        wait(&w, draft, &p.draft_sortie, json!(null), true),
    );
    assert_eq!(
        standing(&w, draft),
        format!("{step}; then main decides the uncertain wait")
    );
    accept(&w, composer, &p.composer_sortie, "composer-done");
    assert_eq!(standing(&w, draft), "Uncertain wait · main decides");
    assert_eq!(
        blocked(&w, draft)["reason"],
        "Uncertain wait · main decides"
    );
    w.apply(
        "prose-again",
        "worker-a",
        wait(&w, draft, &p.draft_sortie, json!(null), false),
    );
    assert_eq!(
        standing(&w, draft),
        "Waits are held with no open prerequisite · main decides"
    );
    let row = goal_row(&w, draft);
    assert_eq!(
        row["why"], "ws-main-1219-composer is accepted",
        "a released prose wait shows its own reason again: {row}"
    );
    w.apply(
        "go-on-now",
        "commander",
        json!({"operation":"comment","thread":draft,"body":"Composer landed; continue"}),
    );
    w.apply("message-restart-now","worker-a",json!({"operation":"assign","thread":draft,"generation":thread(&w,draft)["generation"],"expected":expected(&w,draft),"session":"worker-b","reason":"Resume after answer","resume_report":"ws-prose-again","resume_trigger":"go-on-now"}));
    assert_eq!(thread(&w, draft)["session"], "worker-b");
}

#[test]
fn a_released_wait_a_slot_still_names_is_held_like_ready_work() {
    let w = Workspace::new();
    let stand = crate::delivery::Overlord::start(&w, vec![]);
    let p = pair(&w);
    let (composer, draft) = (p.composer.as_str(), p.draft.as_str());
    w.apply(
        "draft-wait",
        "worker-a",
        wait(&w, draft, &p.draft_sortie, json!([composer]), false),
    );
    accept(&w, composer, &p.composer_sortie, "composer-done");
    company(&w, "standing-b", "worker-b");
    let offered = || {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "select", &w.endpoint])
            .arg(w.credential("worker-b"))
            .output()
            .unwrap();
        let view = crate::success(output);
        let rows = view["selection"].as_array().unwrap();
        rows.iter()
            .find(|row| row["task"] == draft)
            .unwrap()
            .clone()
    };
    assert_eq!(offered()["candidate"], true, "{}", offered());

    let root = w.directory.path();
    let project = crate::seat_loop::project(root);
    let digest = Sha256::digest(draft.as_bytes());
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    let owner = format!("ar-{}-1", &hex[..16]);
    let claimed = std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["slot", "claim"])
        .arg(&project)
        .arg(&owner)
        .env("AC_SLOTS", root.join("controller-slots"))
        .env("AC_SLOT_COUNT", "1")
        .env("HOME", root)
        .output()
        .unwrap();
    crate::success(claimed);

    let row = offered();
    assert_eq!(row["candidate"], false, "{row}");
    assert_eq!(row["blocked"][0]["code"], "start_held", "{row}");
    let next = format!("{owner} takes it, or main releases slot 1");
    assert_eq!(turn(&w, draft)["step"], next.as_str());
    let home = blocked(&w, draft);
    assert_eq!(home["state"], "on_hold", "{home}");
    let woken = wake(&w, &stand, "worker-b");
    let held = format!("{draft} (start_held)");
    assert!(
        woken["not_now"].as_array().unwrap().contains(&json!(held)),
        "{woken}"
    );
}
