use super::*;

fn held() -> (Workspace, Overlord, String, Value) {
    let (w, stand, thread, sortie) = taken_by_b();
    file(&w, &thread, &sortie, "report-b", "report");
    assert_eq!(waiting(&w), ["report-b"]);
    (w, stand, thread, sortie)
}

fn file(w: &Workspace, thread: &str, sortie: &Value, key: &str, operation: &str) {
    let mut record = json!({"operation":operation,"task":thread,"expected":w.basis(),"sortie":sortie});
    let more = if operation == "wait" {
        json!({"reason":"Which base?","resume_when":"Main answers","uncertain":true})
    } else {
        json!({"summary":"Ready to judge.","evidence":[{"reference":"fixture","observation":"Checked."}]})
    };
    record.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    w.apply(key, "worker-b", record);
}

fn waiting(w: &Workspace) -> Vec<String> {
    let pending = w.show()["delivery"]["pending"].clone();
    let rows = pending.as_array().unwrap().iter().filter(|row| row["session"] == "worker-c");
    rows.flat_map(|row| row["messages"].as_array().unwrap().clone())
        .map(|message| message["id"].as_str().unwrap().to_owned())
        .collect()
}

fn decide(w: &Workspace, thread: &str, how: &str) {
    let mut expected = w.basis();
    expected["mission_revision"] = w.show()["journal"]["tasks"][0]["revisions"].as_array().unwrap().last().unwrap()["mission_revision"].clone();
    let command = match how {
        "revise" => json!({"operation":"revise","task":thread,"expected":expected,"title":"Deliver","requirements":"Repair it.","consumer":"commander","reason":"Repair"}),
        "cancel" => json!({"operation":"cancel","task":thread,"expected":expected,"reason":"Stopped"}),
        verdict => json!({"operation":"assess","task":thread,"expected":expected,"report":"ws-report-b","verdict":verdict,"summary":"Judged.","evidence":[{"reference":"fixture","observation":"Counterexample: Lost input.\nRuled out by checking input."}]}),
    };
    w.apply(how, "commander", command);
}

#[test]
fn a_report_is_typed_only_while_its_task_waits_on_it() {
    for how in ["revise", "cancel", "accept", "reject"] {
        let (w, stand, thread, _) = held();
        let before = stand.posts(200).len();
        w.apply("said","worker-c",json!({"operation":"comment","thread":thread,"body":"An unrelated remark."}));
        assert_eq!(waiting(&w), ["report-b"], "a remark decides nothing");
        decide(&w, &thread, how);
        assert_eq!(waiting(&w), [""; 0], "{how}");
        let posts = until("the worker receives the remark", || {
            let posts = stand.posts(200);
            posts.iter().any(|post| post["text"].as_str().unwrap_or("").contains("An unrelated remark")).then_some(posts)
        });
        assert_eq!(posts.len(), before + 1, "{how}: only the remark reaches the worker: {posts:?}");
        stand.rounds();
        assert_eq!(stand.posts(200).len(), before + 1, "{how}: retirement types nothing more into the wrong pane");
        let view = w.show();
        let notice = view["comments"].as_array().unwrap().iter().find(|c| c["id"] == "report-b").unwrap();
        assert_eq!(notice["acknowledged_by"], json!([]), "retirement records no read");
        stand.set(vec![pane("%1", "codex", "fixture-c", "idle", json!({}))]);
        w.apply("amend-b","worker-b",json!({"operation":"amend","thread":thread,"comment":"report-b","body":"Corrected."}));
        let typed = receive(&w, &stand, before + 1, "fixture-c");
        assert!(typed["text"].as_str().unwrap().contains("> Corrected."));
    }
}

#[test]
fn a_wait_and_then_a_newer_report_replace_the_one_before() {
    let (w, _stand, thread, sortie) = held();
    file(&w, &thread, &sortie, "wait-b", "wait");
    assert_eq!(waiting(&w), ["wait-b"]);
    file(&w, &thread, &sortie, "report-c", "report");
    assert_eq!(waiting(&w), ["report-c"]);
    rotate_main(&w, || {});
    let pending = w.show()["delivery"]["pending"].clone();
    assert_eq!(super::without_messages(pending), json!([{"session":"worker-e","thread":thread,"count":1}]));
}

#[test]
fn a_report_dropped_by_an_edit_of_the_goal_is_still_typed() {
    let (w, _stand, thread, _) = held();
    let view = w.show();
    w.apply("goal","commander",json!({"operation":"interpret","thread":thread,"basis":view["threads"][0]["basis"],"mission":view["journal"]["tasks"][0]["mission"],"mission_revision":1,"title":"Deliver","intent":"A changed intent.","source":view["comments"][0]["source"],"reason":"The goal changed."}));
    assert_eq!(w.show()["journal"]["tasks"][0]["state"]["phase"], "ready");
    assert_eq!(waiting(&w), ["report-b"]);
    decide(&w, &thread, "revise");
    assert_eq!(waiting(&w), [""; 0]);
}

#[test]
fn a_review_main_wrote_on_the_report_retires_its_notice_and_an_automatic_one_does_not() {
    let (w, _stand, thread, _) = held();
    let review = |key: &str, report: Value| {
        w.apply(key,"worker-c",json!({"operation":"comment","thread":thread,"landing_review":true,"report":report,"body":"Reviewed."}));
    };
    review("automatic", Value::Null);
    assert_eq!(waiting(&w), ["report-b"]);
    review("main", json!("ws-report-b"));
    assert_eq!(waiting(&w), [""; 0]);
    assert_eq!(w.show()["journal"]["tasks"][0]["state"]["phase"], "reported");
}
