use super::*;

#[test]
fn a_named_stand_in_cannot_assess_its_own_report() {
    let mut w = Workspace::new();
    let (thread, _, _) = trial(&mut w, 4, 0);
    let basis = crate::conversation::thread(&w, &thread)["basis"].clone();
    let task = w.apply(
        "own-task",
        "commander",
        json!({
            "operation":"work","thread":thread,"basis":basis,"mission":"ws-request-mission",
            "mission_revision":1,"title":"Check a result","consumer":GROK,"session":GROK,
            "requirements":"1. Counterexample: No result.\n2. Read the result."
        }),
    )["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    w.apply(
        "take",
        GROK,
        json!({"operation":"take","task":task,"expected":w.basis_for(&task)}),
    );
    w.apply("report", GROK, json!({"operation":"report","task":task,"expected":w.basis_for(&task),
        "sortie":"ws-take","summary":"Read the result.","evidence":[{"reference":"fixture","observation":"Result present."}]}));
    let verdict = json!({"operation":"assess","task":task,"expected":w.basis_for(&task),
        "report":"ws-report","verdict":"accept","summary":"Checked.",
        "evidence":[{"reference":"fixture","observation":"Counterexample: No result.\nRuled out by reading the result."}]});
    w.reject("self-judge", GROK, verdict.clone());
    w.reject("unnamed-judge", "commander", verdict);
    let view = w.show();
    let row = view["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == task)
        .unwrap();
    assert_eq!(row["latest_report"], "ws-report");
    assert_eq!(row["state"]["phase"], "reported");
    assert_eq!(row["assessments"], json!([]));
}

#[test]
fn reassigning_the_source_after_wake_stops_stand_in_work_and_handover() {
    let mut w = Workspace::new();
    let (thread, _, first) = trial(&mut w, 2, 0);
    let wake = |comment: &str, digest: &str| json!({"operation":"wake","thread":thread,"comment":comment,"digest":digest});
    let work = |comment: &str, key: &str| {
        let basis = crate::conversation::thread(&w, &thread)["basis"].clone();
        json!({"operation":"work","thread":thread,"basis":basis,
            "mission":"ws-request-mission","mission_revision":1,
            "title":"Check the requested file","consumer":"worker-b","session":"worker-a",
            "requirements":"1. Counterexample: The file is absent.\n2. Read the file.",
            "in_reply_to":comment,"wake_key":key})
    };
    w.apply("first-wake", GROK, wake("words", &first));
    w.apply("first-task", GROK, work("words", "first-wake"));
    w.apply(
        "next-file",
        "commander",
        json!({"operation":"comment","thread":thread,"body":"Check the second file too."}),
    );
    let second = digest(&w, "next-file");
    w.apply("second-wake", GROK, wake("next-file", &second));
    w.apply(
        "delegate",
        "commander",
        json!({"operation":"assign","thread":thread,"session":"worker-a",
            "generation":crate::conversation::thread(&w, &thread)["generation"],
            "reason":"The member now owns this conversation."}),
    );
    let before = w.show();
    w.reject("late-task", GROK, work("next-file", "second-wake"));
    for (comment, digest, key) in [
        ("words", first, "first-wake"),
        ("next-file", second, "second-wake"),
    ] {
        w.reject(
            &format!("late-{comment}"),
            GROK,
            json!({"operation":"comment","thread":thread,"body":"I checked the file.",
                "in_reply_to":comment,"reply_digest":digest,"wake_key":key,"outcome":"handed_over"}),
        );
    }
    let after = w.show();
    assert_eq!(after["journal"]["tasks"], before["journal"]["tasks"]);
    assert_eq!(after["message_outcomes"], before["message_outcomes"]);
    assert!(after["owed_replies"].as_array().unwrap().iter().any(|row| {
        row["thread"] == thread && row["comment"] == "next-file" && row["session"] == "worker-a"
    }));
    w.apply(
        "member-result",
        "worker-a",
        json!({"operation":"comment","thread":thread,
        "in_reply_to":"next-file","body":"The second file is readable."}),
    );
    let answered = w.show();
    assert!(
        answered["message_outcomes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["source"] == "next-file"
                && row["reference"] == "member-result"
                && row["kind"] == "answered")
    );
    assert!(
        !answered["owed_replies"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["comment"] == "next-file")
    );
    w.apply(
        "member-ask",
        "commander",
        json!({"operation":"comment","thread":thread,"body":"Check again."}),
    );
    w.apply(
        "member-promise",
        "worker-a",
        json!({"operation":"promise","thread":thread,
        "source":"member-ask","body":"I will check again.","deadline":"2099-01-01T00:00:00Z"}),
    );
    assert!(
        w.show()["promises"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["source"] == "member-ask")
    );
}

#[test]
fn an_assigned_member_can_record_an_explicit_answer_without_a_stand_in() {
    let w = Workspace::new();
    w.open();
    w.apply(
        "member-answer",
        "worker-a",
        json!({"operation":"comment","thread":"ws-request-task",
        "in_reply_to":"request","outcome":"answered","body":"I read it."}),
    );
    assert!(
        w.show()["message_outcomes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["source"] == "request"
                && row["reference"] == "member-answer"
                && row["kind"] == "answered")
    );
}

#[test]
fn a_stand_in_opens_work_without_main_and_the_member_result_returns_as_handed_over() {
    let mut w = Workspace::new();
    let (thread, _source, text) = trial(&mut w, 4, 0);
    let wake = json!({"operation":"wake","thread":thread,"comment":"words","digest":text});
    w.reject(
        "worker-answer-blocked",
        "worker-b",
        json!({"operation":"comment","thread":thread,"body":"I answer before the stand-in.","in_reply_to":"words","outcome":"answered"}),
    );
    w.reject(
        "worker-outcome-blocked",
        "worker-b",
        json!({"operation":"message_outcome","thread":thread,"source":"words","kind":"answered","reference":"words"}),
    );
    w.reject(
        "standin-outcome-blocked",
        GROK,
        json!({"operation":"message_outcome","thread":thread,"source":"words","kind":"handed_over","reference":"words"}),
    );
    let first = w.apply("wake-1", GROK, wake.clone());
    assert_eq!(first["result"]["origin"], "commander");
    assert_eq!(first["result"]["state"], "claimed");
    assert_eq!(first["result"]["grant"], "grant-officer");
    assert_eq!(first["authority"]["kind"], "grant");
    assert_eq!(first["result"]["wakes_used"], 1);
    w.stop();
    w.start();
    assert_eq!(w.apply("wake-1", GROK, wake.clone()), first);
    let wake_rows: i64 = rusqlite::Connection::open(w.store.join("journal.sqlite3"))
        .unwrap()
        .query_row(
            "SELECT COUNT(*) FROM workspace_stand_in_wakes WHERE thread=?1 AND comment='words'",
            [&thread],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(wake_rows, 1);
    w.reject("wake-dup", GROK, wake);

    let basis = &crate::conversation::thread(&w, &thread)["basis"];
    let work = json!({"operation":"work","thread":thread,"basis":basis,
        "mission":"ws-request-mission","mission_revision":1,
        "title":"Make the disposable change","requirements":"1. Counterexample: Nothing changes.\n2. The disposable file changes.",
        "consumer":"worker-b","session":"worker-a","in_reply_to":"words","wake_key":"wake-1"});
    let mut missing = work.clone();
    missing.as_object_mut().unwrap().remove("wake_key");
    w.reject("missing-wake", GROK, missing);
    let made = w.apply("work-open", GROK, work.clone());
    let task = made["result"]["object"].as_str().unwrap().to_owned();
    w.stop();
    w.start();
    assert_eq!(w.apply("work-open", GROK, work.clone()), made);
    let view = w.show();
    let tasks = view["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t["id"] == task)
        .count();
    assert_eq!(tasks, 1);
    let mut changed = work.clone();
    changed["title"] = json!("A duplicate attempt");
    w.reject("work-dup", GROK, changed);

    let expected = w.basis_for(&task);
    let taken = w.apply(
        "take",
        "worker-a",
        json!({"operation":"take","task":task,"expected":expected}),
    );
    let sortie = taken["result"]["key"].as_str().unwrap().to_owned();
    let commit = "a".repeat(40);
    w.apply(
        "report",
        "worker-a",
        json!({"operation":"report","task":task,"expected":w.basis_for(&task),"sortie":sortie,
            "summary":"Changed the disposable file.","commit":commit,
            "evidence":[{"reference":"fixture","observation":"The disposable change was observed."}]}),
    );
    let report = w.show()["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == task)
        .unwrap()["latest_report"]
        .as_str()
        .unwrap()
        .to_owned();
    let assessed = w.apply(
        "assess",
        GROK,
        json!({"operation":"assess","task":task,"expected":w.basis_for(&task),"report":report,"verdict":"accept",
            "summary":"The stand-in checked the result against the original words.",
            "evidence":[{"reference":"fixture","observation":"Counterexample: Nothing changes.\nRuled out by the member report and the observed disposable change."}]}),
    );
    assert_eq!(assessed["result"]["state"]["phase"], "accepted");
    let view = w.show();
    let row = view["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == task)
        .unwrap();
    assert_eq!(
        row["assessments"].as_array().unwrap().last().unwrap()["consumer"],
        GROK
    );

    let handed = w.apply(
        "handover",
        GROK,
        json!({"operation":"comment","thread":thread,"body":"The change is installed and the result is ready.",
            "in_reply_to":"words","reply_digest":text,"wake_key":"wake-1","outcome":"handed_over"}),
    );
    assert_eq!(handed["result"]["comment"], "handover");
    assert_eq!(handed["result"]["origin"], "commander");
    let effect: String = rusqlite::Connection::open(w.store.join("journal.sqlite3"))
        .unwrap()
        .query_row(
            "SELECT effect FROM workspace_stand_in_wakes WHERE thread=?1 AND comment='words'",
            [&thread],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(effect, task);
    let view = w.show();
    let current = &view["main_brief"]["officer"];
    assert_eq!(current["latest"]["settled"], true);
    assert_eq!(current["latest"]["reply"]["actor"], GROK);
    assert!(
        current["left"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["comment"] != "words")
    );
    let reply = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "handover")
        .unwrap();
    assert_eq!(reply["stand_in_at_write"], true);
    let recorded: i64 = rusqlite::Connection::open(w.store.join("journal.sqlite3"))
        .unwrap()
        .query_row(
            "SELECT json_extract(source,'$.record.stand_in') FROM workspace_comments WHERE id='handover'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(recorded, 1);
    let outcome = view["message_outcomes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["reference"] == "handover")
        .unwrap();
    assert_eq!(outcome["kind"], "handed_over");
    assert_eq!(outcome["source"], "words");
    let mut second = json!({"operation":"comment","thread":thread,"body":"Another answer.",
        "in_reply_to":"words","reply_digest":text,"wake_key":"wake-1","outcome":"handed_over"});
    assert_eq!(second["outcome"], "handed_over");
    w.reject("handover-again", GROK, second.take());
    w.reject(
        "worker-answer",
        "worker-b",
        json!({"operation":"comment","thread":thread,"body":"I answer for main.",
            "in_reply_to":"words","outcome":"answered"}),
    );
}
