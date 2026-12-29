use super::Workspace;
use serde_json::json;

fn instruction(view: &serde_json::Value, id: &str) -> serde_json::Value {
    view["main_brief"]["instructions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == id)
        .cloned()
        .unwrap()
}

fn listed(view: &serde_json::Value, list: &str, id: &str) -> bool {
    let rows = view["main_brief"][list].as_array().unwrap();
    rows.iter().any(|row| row["id"] == id)
}

#[test]
fn a_returning_main_sees_valid_superseded_and_uncertain_in_one_place() {
    let w = Workspace::new();
    let thread = crate::conversation::start(&w);
    w.apply(
        "brief-open",
        "commander",
        json!({"operation":"open","title":"Brief work","body":"Check continuity","requirements":"Keep open work visible","session":"worker-a","consumer":"commander"}),
    );
    let open_id = w.show()["journal"]["tasks"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    w.apply(
        "brief-b",
        "commander",
        json!({"operation":"comment","thread":thread,"body":"sonnet 금지, no Codex outside main"}),
    );
    let view = w.show();
    assert_eq!(view["main_brief"]["main_session"], "worker-a");
    assert_eq!(instruction(&view, "intent")["standing"], "uncertain");
    assert_eq!(instruction(&view, "brief-b")["standing"], "valid");
    w.apply(
        "brief-reply",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":"noted"}),
    );
    w.apply(
        "brief-outcome",
        "worker-a",
        json!({"operation":"message_outcome","thread":thread,"source":"intent","kind":"declined","reference":"brief-reply","reason":"reversed by later instruction"}),
    );
    let latest = &officer(&w)["latest"];
    assert_eq!(latest["comment"], "brief-b");
    assert_eq!(
        latest["reply"],
        json!(null),
        "only the first request was declined"
    );
    assert_eq!(latest["settled"], false);
    w.apply(
        "brief-amend-b",
        "commander",
        json!({"operation":"amend","thread":thread,"comment":"brief-b","body":"sonnet 금지, no Codex outside main (final)"}),
    );
    w.apply(
        "brief-promise",
        "worker-a",
        json!({"operation":"promise","thread":thread,"body":"I will keep the constraint","source":"brief-b","deadline":"2030-01-01T00:00:00Z"}),
    );
    let view = w.show();
    assert_eq!(instruction(&view, "intent")["standing"], "superseded");
    assert_eq!(instruction(&view, "brief-b")["standing"], "valid");
    assert!(
        instruction(&view, "brief-b")["body"]
            .as_str()
            .unwrap()
            .contains("final")
    );
    assert_eq!(
        view["main_brief"]["superseded_texts"][0]["body"],
        "sonnet 금지, no Codex outside main"
    );
    assert!(listed(&view, "open_work", &open_id));
    assert_eq!(view["main_brief"]["open_work"][0]["title"], "Brief work");
    assert!(listed(&view, "open_promises", "brief-promise"));
    let promise = &view["main_brief"]["open_promises"][0];
    assert_eq!(promise["deadline"], "2030-01-01T00:00:00Z");
    assert_eq!(promise["body"], "I will keep the constraint");
    // Interrupt: another enrolled session takes the post.
    w.apply(
        "brief-bind-b",
        "worker-b",
        crate::conversation::binding(1, "worker-b"),
    );
    let view = w.show();
    assert_eq!(view["main_brief"]["main_session"], "worker-b");
    let latest = &view["main_brief"]["officer"]["latest"];
    assert_eq!(
        latest["reply"],
        json!(null),
        "a promise records no read digest"
    );
    assert_eq!(latest["settled"], false);
    assert_eq!(instruction(&view, "intent")["standing"], "superseded");
    assert_eq!(instruction(&view, "brief-b")["standing"], "valid");
    // The superseded instruction appears zero times among valid bodies, and
    // the latest constraint is the valid one.
    let valid: Vec<&str> = view["main_brief"]["instructions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["standing"] == "valid")
        .map(|i| i["body"].as_str().unwrap())
        .collect();
    assert_eq!(valid, vec!["sonnet 금지, no Codex outside main (final)"]);
    assert!(listed(&view, "open_work", &open_id));
    assert!(listed(&view, "open_promises", "brief-promise"));
    assert!(
        !view["main_brief"]["waiting_delivery"]
            .as_array()
            .unwrap()
            .is_empty(),
        "waiting delivery is in the same place"
    );
}

fn officer(w: &Workspace) -> serde_json::Value {
    w.show()["main_brief"]["officer"].clone()
}

fn forget_recorded_route(w: &Workspace, id: &str) {
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.busy_timeout(std::time::Duration::from_secs(5)).unwrap();
    let changed = db
        .execute(
            "UPDATE workspace_comments SET source=json_remove(source,'$.record.main_route') WHERE id=?1",
            [id],
        )
        .unwrap();
    assert_eq!(changed, 1);
}

fn task_thread(w: &Workspace, task: &str) -> String {
    w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["target"]["kind"] == "task" && t["target"]["id"] == task)
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[path = "handover.rs"]
mod handover_tests;

#[path = "handover_legacy.rs"]
mod handover_legacy_tests;

#[path = "officer.rs"]
mod officer_tests;
