use super::*;

#[test]
fn a_dedicated_chat_reads_only_its_own_words_in_the_officer_seat() {
    let w = Workspace::new();
    let thread = start(&w);
    let (server, token) = relay(&w, &thread, "worker-b");
    let path = w.directory.path().join("other-chat");
    let mut other = entry(&w, "127.0.0.1:0", &path, "worker-b", &thread, "write");
    other.env("AC_MCP_CONVERSATION", "example/other");
    let other = launch(other);
    let key = fs::read_to_string(path).unwrap();
    let latest = |args: Value| {
        let (failed, body) = call(&server.url, &token, "status", args);
        assert!(!failed, "{body}");
        let status: Value = serde_json::from_str(&body).unwrap();
        (body, status["officer"]["latest"].clone())
    };
    let hidden = |words: &str| {
        for args in [json!({}), json!({"board":"full"})] {
            let (body, seen) = latest(args);
            assert!(!body.contains(words), "{body}");
            let status: Value = serde_json::from_str(&body).unwrap();
            assert!(!status["officer"].to_string().contains("digest"));
            assert!(seen["comment"].is_string() && seen.get("body").is_none());
        }
        for name in ["evidence", "decisions"] {
            let (failed, body) = call(&server.url, &token, name, json!({}));
            assert!(!failed && !body.contains(words), "{body}");
        }
    };
    hidden("first-use journey");
    let mut foreign = say("one", None, "Words of the other chat");
    foreign["conversation"] = json!("example/other");
    assert!(!call(&other.url, &key, "record_statement", foreign.clone()).0);
    hidden("Words of the other chat");
    let (failed, refusal) = call(&server.url, &token, "record_statement", foreign);
    assert!(failed && !refusal.contains("Words of the other chat"));
    assert!(
        !call(
            &other.url,
            &key,
            "propose_goal",
            json!({"key":"g","title":"Title of the other chat","intent":"Private"})
        )
        .0
    );
    hidden("Title of the other chat");
    let mut own = say("own", None, "Words of this chat");
    own["event"] = json!("own-item");
    assert!(!call(&server.url, &token, "record_statement", own).0);
    for args in [json!({}), json!({"board":"full"})] {
        let (_, seen) = latest(args);
        assert!(
            seen["body"]
                .as_str()
                .unwrap()
                .ends_with("Words of this chat")
        );
        assert!(seen.get("digest").is_none());
    }
    w.apply(
        "vacate",
        "commander",
        json!({"operation":"revoke_commission","commission":"commission","reason":"Leave the seat empty"}),
    );
    let (impostor, theirs) = relay(&w, &thread, "worker-a");
    let mut claimed = say("claimed", None, "Another session naming this chat");
    claimed["event"] = json!("claimed-item");
    assert!(!call(&impostor.url, &theirs, "record_statement", claimed).0);
    hidden("Another session naming this chat");
}

#[test]
fn a_request_whose_sender_becomes_main_stays_listed_until_it_is_read() {
    let w = Workspace::new();
    let thread = start(&w);
    let (server, token) = relay(&w, &thread, "worker-b");
    let sent = say("first", None, "Sent before the seat");
    assert!(!call(&server.url, &token, "record_statement", sent).0);
    let id = peer_debts(&w)[0]["comment"].clone();
    let digest = peer_debts(&w)[0]["digest"].clone();
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    let seen = || {
        let view = w.show();
        let has = |rows: &Value| rows.as_array().unwrap().iter().any(|r| r["comment"] == id);
        (
            has(&view["owed_replies"]),
            has(&view["main_brief"]["officer"]["left"]),
        )
    };
    assert_eq!(seen(), (false, true));
    w.apply("bind-a-again", "worker-a", binding(2, "worker-a"));
    assert_eq!(seen(), (true, true));
    w.apply("bind-b-again", "worker-b", binding(3, "worker-b"));
    w.apply(
        "read-own",
        "worker-b",
        json!({"operation":"acknowledge","thread":thread,"comment":id,"digest":digest}),
    );
    assert_eq!(seen(), (false, false));
}

#[test]
fn a_request_left_while_no_main_is_bound_waits_for_the_next_one() {
    let w = Workspace::new();
    let thread = start(&w);
    let (server, token) = relay(&w, &thread, "worker-b");
    w.apply(
        "vacate",
        "commander",
        json!({"operation":"revoke_commission","commission":"commission","reason":"Leave the seat empty"}),
    );
    let post = |args| call(&server.url, &token, "record_statement", args);
    let statement = say("first", None, "Nobody is seated");
    let receipt = post(statement.clone());
    assert!(!receipt.0, "{}", receipt.1);
    assert_eq!(receipt, post(statement));
    assert!(!post(say("second", Some("first"), "Corrected meanwhile")).0);
    let goal = json!({"key":"g1","title":"Vacant goal","intent":"Keep it"});
    assert!(!call(&server.url, &token, "propose_goal", goal).0);
    w.apply(
        "malformed",
        "worker-b",
        json!({"operation":"comment","thread":thread,"body":"Session goal proposal\nnot a proposal"}),
    );
    let left = || {
        w.show()["main_brief"]["officer"]["left"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["origin"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(left(), ["commander", "unverified_quote", "goal_proposal"]);
    commission_main(&w, "next");
    let mut bind = binding(0, "worker-a");
    bind["commission"] = json!("next");
    w.apply("bind-next", "worker-a", bind);
    let debts = peer_debts(&w);
    assert_eq!(debts.len(), 2, "{debts:?}");
    assert!(
        debts[0]["body"]
            .as_str()
            .unwrap()
            .ends_with("Corrected meanwhile")
    );
    assert_eq!(left(), ["commander", "unverified_quote", "goal_proposal"]);
    for (key, debt) in ["one", "two"].into_iter().zip(&debts) {
        w.apply(key, "worker-a", json!({"operation":"comment","thread":thread,"body":"Taken up","in_reply_to":debt["comment"],"reply_digest":debt["digest"]}));
    }
    assert_eq!(left(), ["commander"]);
    let route = w.apply(
        "elsewhere",
        "commander",
        json!({"operation":"discuss","target":{"kind":"session","id":"worker-a"},"body":"For one worker","session":"worker-a"}),
    )["result"]["thread"]
        .clone();
    let refused = w
        .command(
            "not-main",
            "worker-b",
            json!({"operation":"comment","thread":route,"body":"Please answer","request_reply":true}),
        )
        .output()
        .unwrap();
    assert!(
        !refused.status.success(),
        "only a main route takes requests"
    );
}
