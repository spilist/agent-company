use super::*;
use sha2::{Digest, Sha256};

#[test]
fn a_message_does_not_restart_a_prose_wait_over_an_earlier_hold() {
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
    let row = w.show()["goals"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["work"].as_array().unwrap())
        .find(|row| row["task"] == draft)
        .unwrap()
        .clone();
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
    accept(&w, composer, &p.composer_sortie, "composer-done");
    assert_eq!(
        standing(&w, draft),
        "Waits are held with no open prerequisite · main decides"
    );
    let row = w.show()["goals"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["work"].as_array().unwrap())
        .find(|row| row["task"] == draft)
        .unwrap()
        .clone();
    assert_eq!(
        row["why"], "ws-main-1219-composer is accepted",
        "a released prose wait shows its own reason again: {row}"
    );
    w.apply(
        "go-on-now",
        "commander",
        json!({"operation":"comment","thread":draft,"body":"Composer landed; continue"}),
    );
    w.apply("message-restart-now","worker-a",json!({"operation":"assign","thread":draft,"generation":thread(&w,draft)["generation"],"expected":expected(&w,draft),"session":"worker-b","reason":"Resume after answer","resume_report":"ws-prose-rewait","resume_trigger":"go-on-now"}));
    assert_eq!(thread(&w, draft)["session"], "worker-b");
}

#[test]
fn a_chain_of_waits_names_who_may_assess_its_end_on_pulse_and_home() {
    let w = Workspace::new();
    let main = start(&w);
    let mission = w.apply("goal", "worker-a", interpret(&w, &main))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut ids = Vec::new();
    for key in ["chain-c", "chain-b", "chain-a"] {
        let id = w.apply(key, "worker-a", work(&w, &main, &mission))["result"]["object"]
            .as_str()
            .unwrap()
            .to_owned();
        let sortie = w.apply(
            &format!("take-{key}"),
            "worker-a",
            take(&id, expected(&w, &id)),
        )["result"]["key"]
            .clone();
        ids.push((id, sortie));
    }
    let [(c, c_sortie), (b, b_sortie), (a, a_sortie)] = &ids[..] else {
        unreachable!()
    };
    w.apply(
        "b-wait",
        "worker-a",
        wait(&w, b, b_sortie, json!([c]), false),
    );
    w.apply(
        "a-wait",
        "worker-a",
        wait(&w, a, a_sortie, json!([b]), false),
    );
    w.apply("c-judge","commander",json!({"operation":"grant","session":"worker-b","scope":{"kind":"target","key":format!("task:{c}")},"capabilities":["assess"],"source":w.show()["comments"][0]["source"],"reason":"The named consumer judges this task."}));
    w.apply("c-report", "worker-a", report(&w, c, c_sortie));
    assert_eq!(standing(&w, a), format!("Waits for {b} · Waiting"));
    assert_eq!(blocked(&w, a)["who"], "worker-b", "{}", blocked(&w, a));
    assert_eq!(turn(&w, a)["who"], "worker-b", "{}", turn(&w, a));
    w.apply(
        "c-judge-revoked",
        "commander",
        json!({"operation":"revoke","grant":"c-judge","reason":"Designation cancelled."}),
    );
    assert_eq!(blocked(&w, a)["who"], "worker-a", "{}", blocked(&w, a));
    assert_eq!(turn(&w, a)["who"], "worker-a", "{}", turn(&w, a));
    w.apply("b-ask", "worker-a", question(&w, b, "commander"));
    assert_eq!(blocked(&w, a)["who"], "commander", "{}", blocked(&w, a));
    assert_eq!(turn(&w, a)["who"], "commander", "{}", turn(&w, a));
    w.apply("b-decide","commander",json!({"operation":"answer","thread":b,"question":"b-ask","basis":thread(&w,b)["basis"],"body":"Whole first use"}));
    assert_eq!(turn(&w, a)["who"], "worker-a", "{}", turn(&w, a));
}

#[test]
fn an_uncertain_wait_over_an_open_hold_names_the_hold_first() {
    let w = Workspace::new();
    let p = pair(&w);
    let (composer, draft) = (p.composer.as_str(), p.draft.as_str());
    w.apply(
        "draft-wait",
        "worker-a",
        wait(&w, draft, &p.draft_sortie, json!([composer]), false),
    );
    w.apply(
        "draft-unsure",
        "worker-a",
        wait(&w, draft, &p.draft_sortie, json!(null), true),
    );
    let step = format!("Waits for {composer} · Running; then main decides the uncertain wait");
    assert_eq!(standing(&w, draft), step);
    assert_eq!(
        blocked(&w, draft)["who"],
        "worker-a",
        "the composer's worker"
    );
    accept(&w, composer, &p.composer_sortie, "composer-done");
    assert_eq!(standing(&w, draft), "Uncertain wait · main decides");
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
