use super::*;
use std::os::unix::fs::PermissionsExt;

pub(super) fn project(w: &Workspace, root: &std::path::Path) {
    let (project, bin) = (root.join("project"), root.join("bin"));
    std::fs::create_dir_all(&project).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    git(&project, &["init", "--quiet"]);
    git(
        &project,
        &["commit", "--quiet", "--allow-empty", "--message", "First"],
    );
    std::fs::write(bin.join("codex"), AGENT).unwrap();
    std::fs::set_permissions(bin.join("codex"), PermissionsExt::from_mode(0o755)).unwrap();
    w.apply("request", "commander", json!({"operation":"open","title":"Note","body":"Write a note","requirements":"A note exists.","consumer":"commander"}));
    w.apply("other", "commander", json!({"operation":"discuss","target":{"kind":"task","id":TASK},"body":"Another discussion","session":null}));
    register_starter(w);
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("z-manage", "commander", json!({"operation":"grant","session":STARTER,"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source,"reason":"The starter manages this task"}));
    w.apply("main-commission", "commander", json!({"operation":"commission","role":"main","sessions":[STARTER],"scope":{"kind":"company"},"capabilities":["manage","work"],"source":w.show()["comments"][0]["source"],"reason":"Main owns returned conversations"}));
    w.apply("main-bind", STARTER, json!({"operation":"bind","commission":"main-commission","generation":0,"session":STARTER,"reason":"Main is active","evidence":[{"reference":"fixture","observation":"Main is registered"}]}));
    let id = "worker-a";
    w.apply(id, "commander", json!({"operation":"register","session":id,"engine":"codex","provider_session":format!("fixture-{id}"),"label":id}));
    assert!(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "key"])
            .arg(&w.store)
            .arg(id)
            .output()
            .unwrap()
            .status
            .success()
    );
}

pub(super) fn marker_for(slots: &std::path::Path, token: &str) -> String {
    let state: Value =
        serde_json::from_slice(&std::fs::read(slots.join("state.json")).unwrap()).unwrap();
    format!(" claim:{}:{token}", state["inventory"].as_str().unwrap())
}

pub(super) fn seed_rows(w: &Workspace, marked: &[(&str, String)]) {
    let mut readings = Vec::new();
    for (subject, summary) in marked {
        readings.push(json!({"subject":subject,"level":"attention","summary":summary}));
    }
    readings.push(json!({"subject":"Heartbeat","level":"attention","summary":"kept"}));
    w.apply(
        "rows",
        STARTER,
        json!({"operation":"observe","valid_seconds":3600,"readings":readings}),
    );
    // A foreign reporter can name the exact same stamped claim.
    w.apply("foreign", "worker-a", json!({"operation":"observe","valid_seconds":3600,"readings":[
        {"subject":"Worker w5 ownerless change","level":"attention","summary":"belongs to another reporter"},
        readings.iter().find(|row| row["subject"] == "Worker w5 exit blocked").unwrap()
    ]}));
}

pub(super) fn shown(w: &Workspace, session: &str, subject: &str) -> Value {
    w.show()["conditions"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|c| c["session"] == json!(session) && c["subject"] == json!(subject))
        .cloned()
        .unwrap_or(Value::Null)
}

pub(super) fn has(w: &Workspace, session: &str, subject: &str) -> bool {
    shown(w, session, subject)["subject"].is_string()
}

fn slot_output_at(slots: &std::path::Path, args: &[&str]) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
    command
        .arg("slot")
        .args(args)
        .env("AC_SLOTS", slots)
        .env("AC_SLOT_COUNT", "5");
    command.output().unwrap()
}

pub(super) fn claim_at(slots: &std::path::Path, project: &str, name: &str) -> String {
    let output = slot_output_at(slots, &["claim", project, name]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice::<Value>(&output.stdout).unwrap()["token"]
        .as_str()
        .unwrap()
        .to_owned()
}

pub(super) fn token_at(slots: &std::path::Path, name: &str) -> String {
    let output = slot_output_at(slots, &["list"]);
    let listed: Value = serde_json::from_slice(&output.stdout).unwrap();
    listed["slots"]
        .as_array()
        .unwrap()
        .iter()
        .find(|slot| slot["owner"] == json!(name))
        .and_then(|slot| slot["token"].as_str().map(str::to_owned))
        .unwrap_or_default()
}

pub(super) fn release_at(slots: &std::path::Path, name: &str) -> std::process::Output {
    let token = token_at(slots, name);
    assert!(!token.is_empty(), "slot list shows no holder {name}");
    slot_output_at(slots, &["release", token.as_str()])
}

fn pass_at(w: &Workspace, name: &str, slots: &std::path::Path) -> std::process::Output {
    let (store, key) = (w.store.to_str().unwrap(), w.credential(STARTER));
    let args = ["pass", store, &w.endpoint, key.to_str().unwrap(), name];
    worker(w, "", &args)
        .env("AC_SLOTS", slots)
        .output()
        .unwrap()
}

#[test]
fn two_slot_roots_one_board_keep_the_other_roots_live_row() {
    let (w, _stand, root) = fixture();
    project(&w, &root);
    let root_a = root.join("slots");
    let root_b = root.join("other-slots");
    let project_dir = root.join("project").to_str().unwrap().to_owned();
    let w5a = claim_at(&root_a, &project_dir, "w5");
    let _w7a = claim_at(&root_a, &project_dir, "w7");
    let w6b = claim_at(&root_b, &project_dir, "w6");
    let m5 = marker_for(&root_a, w5a.as_str());
    let m6 = marker_for(&root_b, w6b.as_str());
    seed_rows(
        &w,
        &[
            ("Worker w5 ownerless change", format!("left behind{m5}")),
            ("Worker w5 exit blocked", format!("blocked{m5}")),
            ("Worker w6 ownerless change", format!("sibling{m6}")),
        ],
    );
    assert!(has(&w, STARTER, "Worker w5 ownerless change"));

    // Inspecting root B, another initialized inventory on the same board, keeps
    // root A's live w5 row.
    let _ = pass_at(&w, "w6", &root_b);
    assert!(
        has(&w, STARTER, "Worker w5 ownerless change")
            && has(&w, STARTER, "Worker w5 exit blocked"),
        "other root must not retract live rows: {}",
        w.show()["conditions"]
    );
    assert!(has(&w, STARTER, "Worker w6 ownerless change"));

    // Releasing w5 under root A and passing there retracts its ended rows only.
    assert!(release_at(&root_a, "w5").status.success());
    let _ = pass_at(&w, "w7", &root_a);
    assert!(!has(&w, STARTER, "Worker w5 ownerless change"));
    assert!(!has(&w, STARTER, "Worker w5 exit blocked"));
    assert!(
        has(&w, STARTER, "Worker w6 ownerless change"),
        "other root's live row stays"
    );
    assert!(has(&w, STARTER, "Heartbeat"), "unrelated row stays");
}

#[test]
fn two_slot_roots_one_board_same_name_ended_keeps_other_live_rows() {
    let (w, _stand, root) = fixture();
    project(&w, &root);
    let root_a = root.join("slots");
    let root_b = root.join("other-slots");
    let project_dir = root.join("project").to_str().unwrap().to_owned();
    // Root A held a w5 and a w9 and released both. Root B still holds w5,
    // with the same worker name and the same slot numbers.
    let _w5a = claim_at(&root_a, &project_dir, "w5");
    let _w7a = claim_at(&root_a, &project_dir, "w7");
    let w9a = claim_at(&root_a, &project_dir, "w9");
    let w5b = claim_at(&root_b, &project_dir, "w5");
    let w6b = claim_at(&root_b, &project_dir, "w6");
    let m9a = marker_for(&root_a, w9a.as_str());
    let m5b = marker_for(&root_b, w5b.as_str());
    let m6b = marker_for(&root_b, w6b.as_str());
    assert!(release_at(&root_a, "w5").status.success());
    assert!(release_at(&root_a, "w9").status.success());
    // The one board row for each worker subject now present is the last
    // emitter's: B's live w5/w6 rows, and A's ended w9 row.
    seed_rows(
        &w,
        &[
            ("Worker w5 ownerless change", format!("left behind{m5b}")),
            ("Worker w5 exit blocked", format!("blocked{m5b}")),
            ("Worker w9 ownerless change", format!("ended in A{m9a}")),
            ("Worker w6 ownerless change", format!("sibling{m6b}")),
        ],
    );
    // Root B's pass keeps every row: w9 is not B's claim.
    let _ = pass_at(&w, "w6", &root_b);
    assert!(
        has(&w, STARTER, "Worker w9 ownerless change"),
        "root B must not retract root A's ended row: {}",
        w.show()["conditions"]
    );
    // Root A's pass retracts only its own ended w9 row; root B's live w5
    // rows stay although the name matches A's released w5 claim.
    let _ = pass_at(&w, "w7", &root_a);
    assert!(!has(&w, STARTER, "Worker w9 ownerless change"));
    assert!(
        has(&w, STARTER, "Worker w5 ownerless change")
            && has(&w, STARTER, "Worker w5 exit blocked"),
        "root A's pass must not retract root B's live w5 rows: {}",
        w.show()["conditions"]
    );
    assert!(has(&w, STARTER, "Worker w6 ownerless change"));
    assert!(has(&w, STARTER, "Heartbeat"), "unrelated row stays");
}

#[test]
fn slot_state_does_not_grow_with_lifetime_worker_names() {
    let (w, _stand, root) = fixture();
    project(&w, &root);
    let slots = root.join("slots");
    let project_dir = root.join("project").to_str().unwrap().to_owned();
    for i in 0..12 {
        let name = format!("g{i}");
        let _ = claim_at(&slots, &project_dir, name.as_str());
        assert!(release_at(&slots, name.as_str()).status.success());
    }
    let state: Value =
        serde_json::from_slice(&std::fs::read(slots.join("state.json")).unwrap()).unwrap();
    assert!(state.get("seen").is_none(), "{state}");
    let inventory = state["inventory"].as_str().unwrap();
    assert_eq!(inventory.len(), 32, "{state}");
    assert!(
        state["slots"].as_array().unwrap().len() <= 5,
        "slots stay bounded: {state}"
    );
    let bytes = std::fs::read(slots.join("state.json")).unwrap().len();
    assert!(bytes < 2048, "state stays small after many claims: {bytes}");
    let _ = &w;
}
