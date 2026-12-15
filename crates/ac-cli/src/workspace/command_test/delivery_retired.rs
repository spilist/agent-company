use super::*;

#[test]
fn reconnect_keeps_fresh_input_beside_retired_notices() {
    let (w, stand, thread) = started(vec![]);
    main_and_worker(&w, &thread);
    for (take, report, verdict) in [("first", "attempt", "reject"), ("retry", "fixed", "accept")] {
        let picked = w.apply(
            take,
            "worker-b",
            json!({"operation":"take","task":thread,"expected":w.basis()}),
        );
        if take == "retry" {
            assert_eq!(picked["result"]["verdict"]["verdict"], "reject");
        }
        w.apply(report,"worker-b",json!({"operation":"report","task":thread,"expected":w.basis(),"sortie":picked["result"]["key"],"summary":"Attempt.","evidence":[{"reference":"fixture","observation":"Checked."}]}));
        w.apply(&format!("judge-{take}"),"commander",json!({"operation":"assess","task":thread,"expected":w.basis(),"report":format!("ws-{report}"),"verdict":verdict,"summary":"Review.","evidence":[{"reference":"fixture","observation":"Counterexample: Lost input.\nRuled out by checking input."}]}));
    }
    w.apply("return-main","worker-c",json!({"operation":"return_thread","thread":thread,"generation":w.show()["threads"][0]["generation"],"session":"worker-b"}));
    // A historical controller outage, followed by real reporter posts on the same route.
    sql(&w, "INSERT INTO workspace_occurrences(key,kind,source,subject,cause,began_at,ended_at)
        VALUES ('duty-occurrence-1-controller','outage','automat','','unknown',datetime('now','-1 minute'),datetime('now'));
        INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest)
        SELECT 'duty-occurrence-1-controller',thread,actor,'Ended outage',recorded_at,source,digest
        FROM workspace_comments WHERE id='ws-retry-verdict';");
    let observe = |key: &str, subjects: &[&str]| {
        let readings: Vec<_> = subjects
            .iter()
            .map(|s| json!({"subject":s,"level":"attention","summary":"Alert"}))
            .collect();
        w.apply(
            key,
            "automat",
            json!({"operation":"observe","valid_seconds":3600,"readings":readings}),
        )
    };
    let opened = observe("open-alerts", &["Ended", "Current", "Question", "Edited"]);
    for occurrence in opened["result"]["occurrences"]["open"].as_array().unwrap() {
        let subject = &occurrence["subject"];
        w.apply(occurrence["key"].as_str().unwrap(), "automat", json!({"operation":"comment","thread":thread,"body":subject,"request_reply":subject=="Question"}));
        if subject == "Edited" {
            w.apply("edit", "automat", json!({"operation":"amend","thread":thread,"comment":occurrence["key"],"body":"Correction"}));
        }
    }
    observe("resolve", &["Current"]);
    // A verdict-shaped id without its take proves nothing.
    sql(
        &w,
        "INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest)
        SELECT 'ws-missing-verdict',thread,actor,'Unlinked',recorded_at,source,digest
        FROM workspace_comments WHERE id='ws-retry-verdict';",
    );
    say(&w, "commander", &thread, "Fresh-input");
    stand.set(vec![pane("%1", "codex", "fixture-c", "idle", json!({}))]);
    let post = stand.post(200, 0);
    let text = post["text"].as_str().unwrap();
    assert!(
        text.contains("Fresh-input")
            && text.contains("> Current")
            && text.contains("> Question")
            && text.contains("> Correction")
            && text.contains("> Unlinked"),
        "{text}"
    );
    assert!(
        !text.contains("> Ended") && !text.contains("ws-retry-verdict"),
        "{text}"
    );
    let view = w.show();
    for id in ["ws-retry-verdict", "duty-occurrence-1-controller"] {
        let row = view["comments"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == id)
            .unwrap();
        assert!(
            !row["acknowledged_by"]
                .as_array()
                .unwrap()
                .contains(&json!("worker-c"))
        );
    }
    w.apply("reopen","commander",json!({"operation":"revise","task":thread,"expected":w.basis(),"title":"Reopened","requirements":"Check again.","consumer":"commander","reason":"New work"}));
    assert_eq!(
        w.show()["delivery"]["pending"],
        json!([{"session":"worker-c","thread":thread,"count":1}])
    );
}
