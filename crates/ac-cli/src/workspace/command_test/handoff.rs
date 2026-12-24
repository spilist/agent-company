use super::*;

#[path = "independent_inbox_test.rs"]
mod independent_inbox_test;
#[path = "independent_result_test.rs"]
mod independent_result_test;

fn read(w: &Workspace, thread: &str, actor: &str, key: &str) {
    w.apply(key, actor, json!({"operation":"acknowledge","thread":thread,"comment":"intent","digest":w.show()["comments"][0]["source"]["snapshot"]}));
}

#[test]
fn handoff_legacy_acknowledgement_without_a_digest_keeps_the_message_pending() {
    let w = Workspace::new();
    let thread = start(&w);
    read(&w, &thread, "worker-a", "legacy-read");
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let changed = db.execute(
        "UPDATE workspace_requests SET request=json_remove(request,'$.command.digest') WHERE key='legacy-read'",
        [],
    ).unwrap();
    assert_eq!(changed, 1);
    let view = w.show();
    assert_eq!(
        view["delivery"]["pending"][0]["commander"],
        json!(["intent"])
    );
    assert_eq!(view["owed_replies"][0]["session"], "worker-b");
}

#[test]
fn handoff_preserves_exact_receipts_and_separate_reply_debt() {
    let w = Workspace::new();
    let thread = start(&w);
    read(&w, &thread, "worker-a", "read");
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    let view = w.show();
    assert_eq!(view["delivery"]["pending"], json!([]));
    assert_eq!(view["main_brief"]["waiting_delivery"], json!([]));
    assert_eq!(view["comments"][0]["acknowledged_by"], json!(["worker-a"]));
    assert_eq!(view["owed_replies"][0]["session"], "worker-b");
    w.apply(
        "reply",
        "worker-b",
        json!({"operation":"comment","thread":thread,"body":"Understood."}),
    );
    w.apply("return-a", "worker-a", binding(2, "worker-a"));
    let view = w.show();
    assert_eq!(view["delivery"]["pending"], json!([]));
    assert_eq!(view["owed_replies"], json!([]));
    w.apply("edit","commander",json!({"operation":"amend","thread":thread,"comment":"intent","body":"Please verify the changed text."}));
    w.apply("return-b", "worker-b", binding(3, "worker-b"));
    let view = w.show();
    assert_eq!(
        view["delivery"]["pending"][0]["commander"],
        json!(["intent"])
    );
    assert_eq!(
        view["owed_replies"][0]["body"],
        "Please verify the changed text."
    );
}

#[test]
fn handoff_keeps_reasoned_resolution_until_the_commander_changes_the_text() {
    let w = Workspace::new();
    let thread = start(&w);
    let digest = w.show()["comments"][0]["source"]["snapshot"].clone();
    w.apply("resolution","worker-a",json!({"operation":"resolve_reply","thread":thread,"source":"intent","digest":digest,"reason":"Acknowledged in person."}));
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    let view = w.show();
    assert_eq!(view["owed_replies"], json!([]));
    assert_eq!(view["main_brief"]["instructions"][0]["standing"], "valid");
    w.apply("decline", "worker-b", json!({"operation":"comment","thread":thread,"body":"I cannot do this.","in_reply_to":"intent","outcome":"declined","reason":"Scope unavailable."}));
    assert_eq!(
        w.show()["main_brief"]["instructions"][0]["standing"],
        "superseded"
    );
    w.apply(
        "edit",
        "commander",
        json!({"operation":"amend","thread":thread,"comment":"intent","body":"Changed my mind."}),
    );
    let view = w.show();
    assert_eq!(view["owed_replies"][0]["body"], "Changed my mind.");
    assert_eq!(view["main_brief"]["instructions"][0]["standing"], "valid");
}

/// The judging seat of a consumer that held main follows the role: after the main changes, the
/// successor accepts the standing report without a revision, while the former main, a third
/// session and a vacant role are refused even with the assess capability.
#[test]
fn handoff_moves_the_judging_seat_of_a_former_main_to_its_successor() {
    let w = Workspace::new();
    start(&w);
    let source = w.show()["comments"][0]["source"].clone();
    for id in ["worker-c", "worker-d"] {
        w.apply(&format!("register-{id}"),"commander",json!({"operation":"register","session":id,"engine":"codex","provider_session":format!("fixture-{id}"),"label":id}));
        let mut key = std::process::Command::new(env!("CARGO_BIN_EXE_ac"));
        key.args(["workspace", "key"]).arg(&w.store).arg(id);
        assert!(key.status().unwrap().success());
    }
    for id in ["worker-a", "worker-b", "worker-c", "worker-d"] {
        w.apply(&format!("grant-{id}"),"commander",json!({"operation":"grant","session":id,"scope":{"kind":"company"},"capabilities":["work","assess"],"source":source,"reason":"Fixture authority outside the main role"}));
    }
    w.apply("job","commander",json!({"operation":"open","title":"Judged by main","body":"Deliver it.","requirements":"The result is delivered.","session":"worker-c","consumer":"worker-a"}));
    let task = "ws-job-task";
    let basis = |w: &Workspace| thread(w, task)["basis"]["task"]["expected"].clone();
    let sortie = w.apply(
        "job-take",
        "worker-c",
        json!({"operation":"take","task":task,"expected":basis(&w)}),
    )["result"]["key"]
        .as_str()
        .unwrap()
        .to_owned();
    w.apply("job-report","worker-c",json!({"operation":"report","gate":{"status":"pass","observation":"cargo xtask verify passed"},"task":task,"expected":basis(&w),"sortie":sortie,"summary":"Delivered.","evidence":[{"reference":"fixture","observation":"Delivered."}]}));
    let reported = basis(&w);
    let accept = |w: &Workspace| json!({"operation":"assess","task":task,"expected":basis(w),"report":"ws-job-report","verdict":"accept","summary":"Observed the delivered result.","evidence":[{"reference":"successor observation","observation":"Counterexample: The result is missing.\nRuled out by reading the delivered result."}]});
    let judge = |w: &Workspace, viewer: &str| {
        w.show_as(viewer)["goals"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|g| g["work"].as_array().unwrap().clone())
            .find(|work| work["task"] == task)
            .unwrap()["judge"]
            .clone()
    };
    assert_eq!(judge(&w, "worker-a"), "worker-a");
    w.reject("early-b", "worker-b", accept(&w));

    w.apply("revoke","commander",json!({"operation":"revoke_commission","commission":"commission","reason":"Replace the holder."}));
    for (key, actor) in [("vacant-a", "worker-a"), ("vacant-b", "worker-b")] {
        w.reject(key, actor, accept(&w));
    }
    // The reporter holds main for a tenure: it inherits no seat over its own report.
    for (session, key) in [("worker-c", "own"), ("worker-b", "next")] {
        w.apply(key,"commander",json!({"operation":"commission","role":"main","sessions":[session],"scope":{"kind":"company"},"capabilities":["manage","assess"],"source":source,"reason":"A later commission."}));
        let mut bind = binding(0, session);
        bind["commission"] = json!(key);
        w.apply(&format!("bind-{key}"), session, bind);
        if session == "worker-c" {
            assert_eq!(judge(&w, "worker-c"), "worker-a", "nobody judges it yet");
            w.reject("own-report", "worker-c", accept(&w));
            w.apply("end-own","commander",json!({"operation":"revoke_commission","commission":key,"reason":"Replace the holder."}));
        }
    }

    assert_eq!(judge(&w, "worker-b"), "worker-b");
    let waits = w.show_as("worker-b")["waiting"].clone();
    let wait = waits
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["task"] == task);
    assert_eq!(wait.unwrap()["session"], "worker-b", "{waits}");
    let refused = [
        ("former-a", "worker-a"),
        ("reporter-c", "worker-c"),
        ("third-d", "worker-d"),
    ];
    for (key, actor) in refused {
        w.reject(key, actor, accept(&w));
    }
    assert_eq!(basis(&w), reported, "the report stands on its revision");
    w.apply("successor-accept", "worker-b", accept(&w));
    let view = w.show();
    let record = view["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == task)
        .unwrap();
    assert_eq!(record["state"]["phase"], "accepted");
    assert_eq!(record["state"]["revision"], reported["revision"]);
    assert_eq!(record["revisions"].as_array().unwrap().len(), 1);
    assert_eq!(record["assessments"][0]["consumer"], "worker-b");
}
