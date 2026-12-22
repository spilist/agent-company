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
        eprintln!(
            "OBSERVED {}",
            json!({
                "stage":stage, "latest":latest["comment"],"reply":latest["reply"]["comment"],
                "settled":latest["settled"],"left":ids(&current["left"]),"owed":ids(&state["owed_replies"]),
                "source":latest["source"]["id"], "digest":latest["digest"]
            })
        );
    };
    observe("01 no answer");
    w.apply(
        "note",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":"Legacy note."}),
    );
    observe("02 ordinary legacy note");
    w.apply("link","worker-a",json!({"operation":"message_outcome","thread":thread,"source":"intent","kind":"answered","reference":"note"}));
    observe("03 explicit legacy outcome");
    w.apply(
        "edit",
        "commander",
        json!({"operation":"amend","thread":thread,"comment":"intent","body":"New text."}),
    );
    observe("04 corrected and unanswered");
    w.apply("missing-digest","worker-a",json!({"operation":"comment","thread":thread,"body":"No recorded version.","in_reply_to":"intent"}));
    observe("05 explicit but missing version");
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
}

#[test]
fn a_link_must_also_come_from_a_main() {
    let w = Workspace::new();
    let thread = crate::conversation::start(&w);
    w.apply(
        "general",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":"General note."}),
    );
    let mark = json!({"operation":"message_outcome","thread":thread,"source":"intent","kind":"answered","reference":"general"});
    let output = w
        .command("peer-link", "worker-b", mark.clone())
        .output()
        .unwrap();
    let after = officer(&w);
    eprintln!(
        "LINK peer-mark accepted={} reply={} settled={} left={}",
        output.status.success(),
        after["latest"]["reply"]["comment"],
        after["latest"]["settled"],
        after["left"].as_array().unwrap().len()
    );
    assert_eq!(after["latest"]["reply"], json!(null));
    assert_eq!(after["latest"]["settled"], false);
    assert_eq!(after["left"].as_array().unwrap().len(), 1);
    w.apply("main-link", "worker-a", mark);
    let confirmed = officer(&w);
    eprintln!(
        "LINK main-mark reply={} settled={} left={}",
        confirmed["latest"]["reply"]["comment"],
        confirmed["latest"]["settled"],
        confirmed["left"].as_array().unwrap().len()
    );
    assert_eq!(confirmed["latest"]["reply"]["comment"], "general");
    assert_eq!(confirmed["latest"]["settled"], true);
    assert_eq!(confirmed["left"], json!([]));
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
    assert_eq!(left(&w).len(), 3);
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
    assert_eq!(officer(&w)["latest"]["reply"], json!(null));
    assert_eq!(officer(&w)["latest"]["settled"], false);
    w.apply(
        "seat-revoke",
        "commander",
        json!({"operation":"revoke_commission","commission":"seat-commission","reason":"Rotate"}),
    );
    let rows = left(&w);
    assert!(rows.iter().all(|r| r.0 != "seat-open"), "{rows:?}");
    assert!(rows.iter().any(|r| r.0 == "seat-second"), "{rows:?}");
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

#[test]
fn the_officer_keeps_the_original_source_and_only_a_reply_to_the_current_text() {
    let w = Workspace::new();
    let thread = crate::conversation::start(&w);
    w.apply(
        "answer",
        "worker-a",
        json!({"operation":"comment","thread":thread,"in_reply_to":"intent","body":"Original answer."}),
    );
    let original = officer(&w);
    assert_eq!(original["latest"]["reply"]["comment"], "answer");
    assert_eq!(original["latest"]["settled"], true);
    assert_eq!(original["left"], json!([]));
    w.apply(
        "correction",
        "commander",
        json!({"operation":"amend","thread":thread,"comment":"intent","body":"Corrected request."}),
    );
    let corrected = officer(&w);
    let latest = &corrected["latest"];
    assert_eq!(latest["body"], "Corrected request.");
    assert_eq!(latest["source"], original["latest"]["source"]);
    assert_ne!(latest["digest"], original["latest"]["digest"]);
    assert_eq!(latest["reply"], json!(null));
    assert_eq!(latest["settled"], false);
    assert_eq!(corrected["left"][0]["digest"], latest["digest"]);
    w.apply(
        "unversioned",
        "worker-a",
        json!({"operation":"comment","thread":thread,"in_reply_to":"intent","body":"Version unknown."}),
    );
    assert_eq!(officer(&w), corrected);
}

#[test]
fn a_relay_request_needs_a_new_reply_after_a_correction() {
    let w = Workspace::new();
    let thread = crate::conversation::start(&w);
    w.apply(
        "relay",
        "worker-b",
        json!({"operation":"comment","thread":thread,"request_reply":true,"body":"Unverified user quote relayed by a session\nOriginal."}),
    );
    let original = officer(&w);
    let answer = |key: &str, view: &serde_json::Value| {
        w.apply(
            key,
            "worker-a",
            json!({"operation":"comment","thread":thread,"in_reply_to":"relay","reply_digest":view["latest"]["digest"],"body":"Confirmed."}),
        );
    };
    answer("first", &original);
    assert_eq!(officer(&w)["latest"]["reply"]["comment"], "first");
    w.apply(
        "relay-edit",
        "worker-b",
        json!({"operation":"amend","thread":thread,"comment":"relay","body":"Unverified user quote relayed by a session\nCorrection."}),
    );
    let corrected = officer(&w);
    assert_eq!(corrected["latest"]["reply"], json!(null));
    assert_ne!(corrected["latest"]["digest"], original["latest"]["digest"]);
    answer("again", &corrected);
    let answered = officer(&w);
    assert_eq!(
        answered["latest"]["reply"],
        json!({"actor":"worker-a","comment":"again"})
    );
    assert_eq!(answered["latest"]["settled"], true);
    assert_eq!(answered["left"][0]["comment"], "intent");
    assert_eq!(answered["left"].as_array().unwrap().len(), 1);
}

#[test]
fn the_officer_list_is_capped_and_says_how_many_more_are_left() {
    let w = Workspace::new();
    let thread = crate::conversation::start(&w);
    for n in 0..22 {
        let id = format!("extra-{n:02}");
        w.apply(
            &id,
            "commander",
            json!({"operation":"comment","thread":thread,"body":format!("Request {n}.")}),
        );
    }
    let current = officer(&w);
    let left = current["left"].as_array().unwrap();
    assert_eq!(left.len(), 20);
    assert_eq!(current["more"], 3);
    assert_eq!(left[0]["comment"], "extra-02");
    assert_eq!(left[19]["comment"], "extra-21");
}

#[test]
fn newer_quotes_never_push_a_commander_message_out_of_the_officer_list() {
    let w = Workspace::new();
    let thread = crate::conversation::start(&w);
    for n in 0..21 {
        w.apply(
            &format!("quote-{n:02}"),
            "worker-b",
            json!({"operation":"comment","thread":thread,"request_reply":true,"body":format!("Unverified user quote relayed by a session\nQuote {n}.")}),
        );
    }
    let current = officer(&w);
    let rows = left(&w);
    assert_eq!((rows.len(), &current["more"]), (20, &json!(2)));
    assert_eq!(rows[0].0, "intent");
    assert_eq!(rows[1].0, "quote-02");
    assert_eq!(rows[19].0, "quote-20");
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
    w.apply(
        "unheld",
        "commander",
        json!({"operation":"comment","thread":thread,"body":"Nobody is seated."}),
    );
    let waiting = left(&w);
    assert_eq!(waiting.len(), 1);
    ack("too-late", "unheld", &waiting[0].2);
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
    assert_eq!(left(&w), waiting);
    w.apply(
        "read-now",
        "worker-b",
        json!({"operation":"acknowledge","thread":thread,"comment":"unheld","digest":waiting[0].2}),
    );
    assert_eq!(left(&w), []);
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
