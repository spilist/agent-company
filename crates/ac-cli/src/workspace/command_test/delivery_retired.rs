use super::*;

#[test]
fn reconnect_keeps_fresh_input_beside_retired_notices() {
    let (w, stand, thread) = started(vec![]);
    main_and_worker(&w, &thread);
    wait_and_resume(&w, &thread, "before");
    submit(&w, &thread, "first", "attempt");
    assess(&w, &thread, "commander", "attempt", "reject");
    main_consumes(&w, &thread);
    let retry = submit(&w, &thread, "retry", "fixed");
    assert_eq!(retry["verdict"]["verdict"], "reject");
    assess(&w, &thread, "worker-c", "fixed", "accept");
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
        !text.contains("Waiting task:") && !text.contains("> Ended") && !text.contains("ws-retry-verdict"),
        "{text}"
    );
    let view = w.show();
    for id in ["hold", "ws-retry-verdict", "duty-occurrence-1-controller"] {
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
                .contains(&json!("worker-c")), "{id}"
        );
    }
    w.apply("reopen","commander",json!({"operation":"revise","task":thread,"expected":w.basis(),"title":"Reopened","requirements":"Check again.","consumer":"commander","reason":"New work"}));
    assert_eq!(
        w.show()["delivery"]["pending"],
        json!([{"session":"worker-c","thread":thread,"count":2}])
    );
}

#[test]
fn a_report_main_judged_on_the_board_retires_beside_newer_reports_and_input() {
    for in_office in [false, true] {
        check_assessment_order(in_office);
    }
}

fn check_assessment_order(in_office: bool) {
    let (w, stand, thread) = started(vec![]);
    main_and_worker(&w, &thread);
    // The commander's verdict does not tell main, so that notice stays.
    submit(&w, &thread, "first", "commander-judged");
    assess(&w, &thread, "commander", "commander-judged", "reject");
    main_consumes(&w, &thread);
    submit(&w, &thread, "second", "main-judged");
    let judge = |by: &str| assess(&w, &thread, by, "main-judged", "reject");
    if in_office {
        judge("worker-c");
    }
    rotate_main(&w, || {
        if !in_office {
            // The judging seat left with the role, so the former main's own grant no longer judges.
            w.reject("vacant-judge","worker-c",json!({"operation":"assess","task":thread,"expected":w.basis(),"report":"ws-main-judged","verdict":"reject","summary":"Review.","evidence":[{"reference":"fixture","observation":"Lost input."}]}));
        }
    });
    if !in_office {
        // The successor inherits the seat and judges the standing report from its own reading.
        let source = w.show()["comments"][0]["source"].clone();
        w.apply("successor-assesses","commander",json!({"operation":"grant","session":"worker-e","scope":{"kind":"target","key":format!("task:{thread}")},"capabilities":["assess"],"source":source,"reason":"Main judges on the board"}));
        judge("worker-e");
    }
    wait_and_resume(&w, &thread, "third");
    submit(&w, &thread, "fourth", "replacement");
    w.apply("return-main","worker-e",json!({"operation":"return_thread","thread":thread,"generation":w.show()["threads"][0]["generation"],"session":"worker-b"}));
    say(&w, "commander", &thread, "Fresh-input");
    stand.set(vec![pane("%1", "codex", "fixture-e", "idle", json!({}))]);
    let text = stand.post(200, 0)["text"].as_str().unwrap().to_owned();
    for kept in ["report:ws-commander-judged", "report:ws-replacement", "Waiting task:", "Fresh-input"] {
        assert!(text.contains(kept), "{kept} missing from {text}");
    }
    assert!(!text.contains("report:ws-main-judged"), "{text}");
    if !in_office {
        return; // Ordinary delivery may now acknowledge this notice.
    }
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let acknowledged: i64 = db
        .query_row("SELECT COUNT(*) FROM workspace_acknowledgements WHERE comment='main-judged'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(acknowledged, 0, "retirement records no read");
    let pending = || w.show()["delivery"]["pending"].clone();
    until("the typed batch counted", || (pending() == json!([])).then_some(()));
    // An amendment is a correction, so the retired notice is selected again.
    w.apply("amend-judged","worker-b",json!({"operation":"amend","thread":thread,"comment":"main-judged","body":"Corrected attempt."}));
    assert_eq!(pending(), json!([{"session":"worker-e","thread":thread,"count":1}]));
}

fn main_consumes(w: &Workspace, thread: &str) {
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("main-assesses","commander",json!({"operation":"grant","session":"worker-c","scope":{"kind":"target","key":format!("task:{thread}")},"capabilities":["assess"],"source":source,"reason":"Main judges on the board"}));
    w.apply("main-consumes","commander",json!({"operation":"revise","task":thread,"expected":w.basis(),"title":"Main judges","requirements":"Check again.","consumer":"worker-c","reason":"Main consumes"}));
}

fn wait_and_resume(w: &Workspace, thread: &str, key: &str) {
    let held = take(w, thread, key)["key"].clone();
    w.apply("hold","worker-b",json!({"operation":"wait","task":thread,"expected":w.basis(),"sortie":held,"reason":"Held","resume_when":"Resumed","uncertain":false}));
    let generation = w.show()["threads"][0]["generation"].clone();
    w.apply("resume","commander",json!({"operation":"assign","thread":thread,"generation":generation,"expected":w.basis(),"session":null,"reason":"Resume"}));
}

fn take(w: &Workspace, thread: &str, key: &str) -> Value {
    w.apply(key, "worker-b", json!({"operation":"take","task":thread,"expected":w.basis()}))["result"].clone()
}

fn submit(w: &Workspace, thread: &str, pick: &str, key: &str) -> Value {
    let picked = take(w, thread, pick);
    w.apply(key,"worker-b",json!({"operation":"report","task":thread,"expected":w.basis(),"sortie":picked["key"],"summary":"Attempt.","evidence":[{"reference":"fixture","observation":"Checked."}]}));
    picked
}

fn assess(w: &Workspace, thread: &str, judge: &str, report: &str, verdict: &str) {
    w.apply(&format!("judge-{report}"),judge,json!({"operation":"assess","task":thread,"expected":w.basis(),"report":format!("ws-{report}"),"verdict":verdict,"summary":"Review.","evidence":[{"reference":"fixture","observation":"Counterexample: Lost input.\nRuled out by checking input."}]}));
}
