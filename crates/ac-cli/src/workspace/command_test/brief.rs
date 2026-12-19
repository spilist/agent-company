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

fn left(w: &Workspace) -> Vec<(String, String, String)> {
    officer(w)["left"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| {
            (
                l["comment"].as_str().unwrap().to_owned(),
                l["origin"].as_str().unwrap().to_owned(),
                l["digest"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[test]
fn a_vacant_officer_seat_keeps_what_is_left_once_and_clears_only_when_a_main_holds_it() {
    let w = Workspace::new();
    let thread = w.apply(
        "seat-open",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"첫 요청","session":null}),
    )["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    // Nobody holds the seat: the commander's request is left, once, and is the latest request.
    let view = officer(&w);
    assert_eq!(view["state"], "vacant");
    assert_eq!(left(&w).len(), 1);
    assert_eq!(left(&w)[0].0, "seat-open");
    assert_eq!(left(&w)[0].1, "commander");
    assert_eq!(view["latest"]["comment"], "seat-open");
    assert_eq!(view["latest"]["reply"], json!(null));
    // A relayed quote is told apart from the commander, and is not a later commander request.
    w.apply(
        "seat-quote",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":"Unverified user quote relayed by a session\n{\"event\":\"e1\"}"}),
    );
    let rows = left(&w);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1].0, "seat-quote");
    assert_eq!(rows[1].1, "unverified_quote");
    assert_eq!(officer(&w)["latest"]["comment"], "seat-quote");
    assert_eq!(officer(&w)["latest"]["origin"], "unverified_quote");
    // A correction replaces the text; it never adds a second row.
    let digest_of_first = left(&w)[0].2.clone();
    w.apply(
        "seat-amend",
        "commander",
        json!({"operation":"amend","thread":thread,"comment":"seat-open","body":"첫 요청 정정"}),
    );
    let rows = left(&w);
    assert_eq!(rows.len(), 2);
    assert_ne!(rows[0].2, digest_of_first);
    // Reading by a session that is not main discharges nothing; a bound main sees the same facts as its delivery.
    let before = left(&w);
    w.show();
    assert_eq!(left(&w), before);
    w.apply(
        "seat-second",
        "commander",
        json!({"operation":"comment","thread":thread,"body":"두 번째 요청"}),
    );
    assert_eq!(officer(&w)["latest"]["comment"], "seat-second");
    assert_eq!(officer(&w)["latest"]["origin"], "commander");
    let source = w.show()["comments"][0]["source"].clone();
    w.apply(
        "seat-commission",
        "commander",
        json!({"operation":"commission","role":"main","sessions":["worker-a"],"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source,"reason":"Fixture main"}),
    );
    w.apply(
        "seat-bind",
        "worker-a",
        json!({"operation":"bind","commission":"seat-commission","generation":0,"session":"worker-a","reason":"Fixture main","evidence":[{"reference":"fixture","observation":"Session enrolled"}]}),
    );
    assert_eq!(officer(&w)["state"], "seated");
    // A bound main that has not held the texts still leaves them listed, connected or not.
    assert_eq!(left(&w).len(), 3);
    // The main holds the corrected text by hand and replies; relief then leaves nothing behind.
    let digest = before[0].2.clone();
    w.apply(
        "seat-ack",
        "worker-a",
        json!({"operation":"acknowledge","thread":thread,"comment":"seat-open","digest":digest}),
    );
    w.apply(
        "seat-reply",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":"받았습니다"}),
    );
    assert_eq!(officer(&w)["latest"]["reply"]["actor"], "worker-a");
    assert_eq!(officer(&w)["latest"]["settled"], false);
    w.apply(
        "seat-revoke",
        "commander",
        json!({"operation":"revoke_commission","commission":"seat-commission","reason":"Rotate"}),
    );
    let rows = left(&w);
    assert!(rows.iter().all(|r| r.0 != "seat-open"), "{rows:?}");
    assert!(rows.iter().any(|r| r.0 == "seat-second"), "{rows:?}");
    // A correction after the hold reopens the item exactly once.
    w.apply(
        "seat-amend-2",
        "commander",
        json!({"operation":"amend","thread":thread,"comment":"seat-open","body":"첫 요청 재정정"}),
    );
    assert_eq!(
        left(&w).iter().filter(|r| r.0 == "seat-open").count(),
        1,
        "{:?}",
        left(&w)
    );
}
