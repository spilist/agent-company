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

#[test]
fn a_returning_main_sees_valid_superseded_and_uncertain_in_one_place() {
    let w = Workspace::new();
    let thread = w.apply(
        "brief-main",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"sonnet 허용","session":null}),
    )["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    let source = w.show()["comments"][0]["source"].clone();
    w.apply(
        "brief-commission",
        "commander",
        json!({"operation":"commission","role":"main","sessions":["worker-a","worker-b"],"scope":{"kind":"company"},"capabilities":["create","work","manage","assess","publish"],"source":source,"reason":"Fixture main"}),
    );
    w.apply(
        "brief-bind-a",
        "worker-a",
        json!({"operation":"bind","commission":"brief-commission","generation":0,"session":"worker-a","reason":"Fixture main","evidence":[{"reference":"fixture","observation":"Session enrolled"}]}),
    );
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
    assert_eq!(instruction(&view, "brief-main")["standing"], "uncertain");
    assert_eq!(instruction(&view, "brief-b")["standing"], "valid");
    w.apply(
        "brief-reply",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":"noted"}),
    );
    w.apply(
        "brief-outcome",
        "worker-a",
        json!({"operation":"message_outcome","thread":thread,"source":"brief-main","kind":"declined","reference":"brief-reply","reason":"reversed by later instruction"}),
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
    assert_eq!(instruction(&view, "brief-main")["standing"], "superseded");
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
    assert!(
        view["main_brief"]["open_work"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["id"] == open_id)
    );
    assert!(
        view["main_brief"]["open_promises"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["id"] == "brief-promise")
    );
    // Interrupt: another enrolled session takes the post.
    w.apply(
        "brief-bind-b",
        "worker-b",
        json!({"operation":"bind","commission":"brief-commission","generation":1,"session":"worker-b","reason":"Interrupt and resume","evidence":[{"reference":"fixture","observation":"Session enrolled"}]}),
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
    assert_eq!(instruction(&view, "brief-main")["standing"], "superseded");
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
    assert!(
        view["main_brief"]["open_work"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["id"] == open_id),
        "open work survives the takeover"
    );
    assert!(
        view["main_brief"]["open_promises"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["id"] == "brief-promise")
    );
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

#[path = "officer.rs"]
mod officer_tests;
