use super::*;

#[test]
fn officer_replay_for_1003() {
    let w = Workspace::new();
    let thread = crate::conversation::start(&w);
    let observe = |stage: &str| {
        let state = w.show();
        let current = &state["main_brief"]["officer"];
        let latest = &current["latest"];
        let ids = |list: &serde_json::Value| {
            list.as_array()
                .unwrap()
                .iter()
                .map(|item| item["comment"].clone())
                .collect::<Vec<_>>()
        };
        let (reply, settled, remaining) = match stage {
            "01 no answer" | "02 ordinary legacy note" => (None, false, vec!["intent"]),
            "03 explicit legacy outcome" => (Some("note"), true, vec![]),
            "04 corrected and unanswered"
            | "05 explicit but missing version"
            | "06 promise with server-stamped digest" => (None, false, vec!["intent"]),
            "07 response to other request" => (None, false, vec!["intent", "second"]),
            "08 response to right request" | "09 later response to other request" => {
                (Some("right"), true, vec!["intent"])
            }
            "10 second corrected and unanswered"
            | "11 second server-stamped promise"
            | "12 handoff"
            | "13 A-B-A" => (None, false, vec!["intent", "second"]),
            "14 linked peer response" => (Some("relay-first"), true, vec!["intent", "second"]),
            "15 peer corrected and unanswered" => (None, false, vec!["intent", "second", "relay"]),
            "16 exact corrected reply" => (Some("relay-again"), true, vec!["intent", "second"]),
            _ => unreachable!(),
        };
        assert_eq!(latest["reply"]["comment"], json!(reply), "{stage}");
        assert_eq!(latest["settled"], settled, "{stage}");
        assert_eq!(
            ids(&current["left"]),
            json!(remaining).as_array().unwrap().clone(),
            "{stage}"
        );
    };
    observe("01 no answer");
    w.apply(
        "note",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":"Legacy note."}),
    );
    observe("02 ordinary legacy note");
    let link = json!({"operation":"message_outcome","thread":thread,"source":"intent","kind":"answered","reference":"note"});
    w.command("peer-link", "worker-b", link.clone())
        .output()
        .unwrap();
    observe("02 ordinary legacy note");
    w.apply("link", "worker-a", link);
    observe("03 explicit legacy outcome");
    let original = officer(&w)["latest"].clone();
    w.apply(
        "edit",
        "commander",
        json!({"operation":"amend","thread":thread,"comment":"intent","body":"New text."}),
    );
    observe("04 corrected and unanswered");
    let corrected = officer(&w);
    assert_eq!(corrected["latest"]["body"], "New text.");
    assert_eq!(corrected["latest"]["source"], original["source"]);
    assert_ne!(corrected["latest"]["digest"], original["digest"]);
    assert_eq!(
        corrected["left"][0]["digest"],
        corrected["latest"]["digest"]
    );
    w.apply("missing-digest","worker-a",json!({"operation":"comment","thread":thread,"body":"No recorded version.","in_reply_to":"intent"}));
    observe("05 explicit but missing version");
    assert_eq!(officer(&w), corrected);
    w.apply("current","worker-a",json!({"operation":"promise","thread":thread,"source":"intent","body":"Deferred check.","deadline":"2030-01-01T00:00:00Z"}));
    observe("06 promise with server-stamped digest");
    w.apply(
        "second",
        "commander",
        json!({"operation":"comment","thread":thread,"body":"Separate question."}),
    );
    let second_original = officer(&w)["latest"]["digest"].clone();
    w.apply("wrong","worker-a",json!({"operation":"promise","thread":thread,"source":"intent","body":"First follow-up.","deadline":"2030-01-01T00:00:00Z"}));
    observe("07 response to other request");
    w.apply(
        "right",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":"Second only.","in_reply_to":"second"}),
    );
    observe("08 response to right request");
    w.apply("older-again","worker-a",json!({"operation":"promise","thread":thread,"source":"intent","body":"First again.","deadline":"2030-01-01T00:00:00Z"}));
    observe("09 later response to other request");
    w.apply("second-revised","commander",json!({"operation":"amend","thread":thread,"comment":"second","body":"Separate question corrected."}));
    observe("10 second corrected and unanswered");
    w.apply("second-current","worker-a",json!({"operation":"promise","thread":thread,"source":"second","body":"Deferred update.","deadline":"2030-01-01T00:00:00Z"}));
    observe("11 second server-stamped promise");
    w.apply(
        "handoff",
        "worker-b",
        crate::conversation::binding(1, "worker-b"),
    );
    observe("12 handoff");
    w.apply(
        "return",
        "commander",
        json!({"operation":"amend","thread":thread,"comment":"second","body":"Separate question."}),
    );
    observe("13 A-B-A");
    assert_ne!(officer(&w)["latest"]["digest"], second_original);
    w.apply("relay","worker-a",json!({"operation":"comment","thread":thread,"request_reply":true,"body":"Unverified user quote relayed by a session\nOriginal quote."}));
    let original = officer(&w)["latest"]["digest"].clone();
    w.apply("relay-first","worker-b",json!({"operation":"comment","thread":thread,"body":"On the original.","in_reply_to":"relay","reply_digest":original}));
    observe("14 linked peer response");
    w.apply("relay-edit","worker-a",json!({"operation":"amend","thread":thread,"comment":"relay","body":"Unverified user quote relayed by a session\nCorrected quote."}));
    observe("15 peer corrected and unanswered");
    let edited = officer(&w)["latest"]["digest"].clone();
    assert_ne!(edited, original);
    w.apply("relay-again","worker-b",json!({"operation":"comment","thread":thread,"body":"On the correction.","in_reply_to":"relay","reply_digest":edited}));
    observe("16 exact corrected reply");
    assert_eq!(officer(&w)["latest"]["reply"]["actor"], "worker-b");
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
fn a_seat_no_main_ever_held_lists_each_request_once_in_its_latest_text() {
    let w = Workspace::new();
    let thread = w.apply(
        "seat-open",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"첫 요청","session":null}),
    )["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    let view = officer(&w);
    assert_eq!(view["state"], "vacant");
    assert_eq!(left(&w).len(), 1);
    assert_eq!(left(&w)[0].0, "seat-open");
    assert_eq!(left(&w)[0].1, "commander");
    assert_eq!(view["latest"]["comment"], "seat-open");
    assert_eq!(view["latest"]["reply"], json!(null));
    w.apply(
        "mcp-seat-quote",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":"Unverified user quote relayed by a session\n{\"event\":\"e1\"}"}),
    );
    let rows = left(&w);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1].0, "mcp-seat-quote");
    assert_eq!(rows[1].1, "unverified_quote");
    assert_eq!(officer(&w)["latest"]["comment"], "mcp-seat-quote");
    assert_eq!(officer(&w)["latest"]["origin"], "unverified_quote");
    let digest_of_first = left(&w)[0].2.clone();
    w.apply(
        "seat-amend",
        "commander",
        json!({"operation":"amend","thread":thread,"comment":"seat-open","body":"첫 요청 정정"}),
    );
    let rows = left(&w);
    assert_eq!(rows.len(), 2);
    assert_ne!(rows[0].2, digest_of_first);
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
    let opened = w.apply(
        "seat-task",
        "commander",
        json!({"operation":"open","title":"Seat","body":"Work","requirements":"Do it","session":"worker-b","consumer":"commander"}),
    );
    let focused = crate::success(
        std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "task", &w.endpoint])
            .arg(w.credential("commander"))
            .arg(opened["result"]["object"].as_str().unwrap())
            .output()
            .unwrap(),
    );
    assert_eq!(
        focused["main_brief"]["officer"]["left"],
        officer(&w)["left"]
    );
}

#[test]
fn the_capped_officer_list_counts_the_rest_and_keeps_commander_messages_before_newer_quotes() {
    let w = Workspace::new();
    let thread = crate::conversation::start(&w);
    let fill = |kind: &str, actor: &str, count: usize, request: serde_json::Value| {
        for n in 0..count {
            w.apply(&format!("{kind}-{n:02}"), actor, request.clone());
        }
    };
    let shown = || {
        let rows = left(&w).into_iter().map(|row| row.0).collect::<Vec<_>>();
        (rows, officer(&w)["more"].clone())
    };
    let quote = "Unverified user quote relayed by a session\nQuote.";
    let quote = json!({"operation":"comment","thread":thread,"request_reply":true,"body":quote});
    fill("quote", "worker-b", 21, quote);
    let (rows, more) = shown();
    assert_eq!((rows.len(), more), (20, json!(2)));
    assert_eq!(
        [&*rows[0], &rows[1], &rows[19]],
        ["intent", "quote-02", "quote-20"]
    );
    let request = json!({"operation":"comment","thread":thread,"body":"Request."});
    fill("extra", "commander", 22, request);
    let (rows, more) = shown();
    assert_eq!((rows.len(), more), (20, json!(24)));
    assert_eq!([&*rows[0], &rows[19]], ["extra-02", "extra-21"]);
}

fn vacate(w: &Workspace) {
    w.apply(
        "vacate",
        "commander",
        json!({"operation":"revoke_commission","commission":"commission","reason":"Leave the seat empty"}),
    );
}

#[test]
fn a_former_main_reading_after_its_tenure_does_not_clear_the_vacant_seat() {
    let w = Workspace::new();
    let thread = crate::conversation::start(&w);
    let ack = |key: &str, comment: &str, digest: &str| {
        w.apply(
            key,
            "worker-a",
            json!({"operation":"acknowledge","thread":thread,"comment":comment,"digest":digest}),
        );
    };
    ack("held", "intent", &left(&w)[0].2);
    vacate(&w);
    assert_eq!(left(&w), [], "a main held the first request in its tenure");
    assert_eq!(officer(&w)["state"], "vacant");
    w.apply(
        "corrected",
        "commander",
        json!({"operation":"amend","thread":thread,"comment":"intent","body":"Corrected."}),
    );
    w.apply(
        "unheld",
        "commander",
        json!({"operation":"comment","thread":thread,"body":"Nobody is seated."}),
    );
    let waiting = left(&w);
    assert_eq!((waiting.len(), &*waiting[0].0), (2, "intent"));
    ack("too-late", "unheld", &waiting[1].2);
    assert_eq!(left(&w), waiting);
    let source = w.show()["comments"][0]["source"].clone();
    w.apply(
        "next",
        "commander",
        json!({"operation":"commission","role":"main","sessions":["worker-b"],"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source,"reason":"Fixture"}),
    );
    w.apply(
        "bind-next",
        "worker-b",
        json!({"operation":"bind","commission":"next","generation":0,"session":"worker-b","reason":"Fixture","evidence":[{"reference":"fixture","observation":"Registered"}]}),
    );
    assert_eq!(officer(&w)["state"], "seated");
    assert_eq!(left(&w), waiting);
    w.apply(
        "read-now",
        "worker-b",
        json!({"operation":"acknowledge","thread":thread,"comment":"unheld","digest":waiting[1].2}),
    );
    assert_eq!(left(&w), waiting[..1]);
}

#[test]
fn a_resolution_by_main_settles_only_the_text_it_named() {
    let w = Workspace::new();
    let thread = crate::conversation::start(&w);
    w.apply(
        "relay",
        "worker-b",
        json!({"operation":"comment","thread":thread,"request_reply":true,"body":"Unverified user quote relayed by a session\nOriginal."}),
    );
    let digest = officer(&w)["latest"]["digest"].clone();
    w.apply(
        "resolved",
        "worker-a",
        json!({"operation":"resolve_reply","thread":thread,"source":"relay","digest":digest,"reason":"Handled in person"}),
    );
    let listed = || left(&w).iter().any(|row| row.0 == "relay");
    assert!(!listed());
    assert_eq!(officer(&w)["latest"]["settled"], true);
    assert_eq!(officer(&w)["latest"]["reply"], json!(null));
    vacate(&w);
    assert!(!listed(), "the next main does not do it again");
    w.apply(
        "relay-edit",
        "worker-b",
        json!({"operation":"amend","thread":thread,"comment":"relay","body":"Unverified user quote relayed by a session\nCorrected."}),
    );
    assert!(listed());
    assert_eq!(officer(&w)["latest"]["settled"], false);
}
