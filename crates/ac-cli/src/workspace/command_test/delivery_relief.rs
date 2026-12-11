use super::*;

fn key(w: &Workspace, id: &str) {
    assert!(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "key"])
            .arg(&w.store)
            .arg(id)
            .output()
            .unwrap()
            .status
            .success()
    );
}
fn main_and_worker(w: &Workspace, thread: &str) -> Value {
    key(w, "worker-a");
    let source = w.show()["comments"][0]["source"].clone();
    w.apply(
        "register-c",
        "commander",
        json!({"operation":"register","session":"worker-c","engine":"codex","provider_session":"fixture-c","label":"worker-c"}),
    );
    key(w, "worker-c");
    w.apply(
        "main-duty",
        "commander",
        json!({"operation":"commission","role":"main","sessions":["worker-c"],"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source,"reason":"Main handles returned work"}),
    );
    w.apply(
        "main-binding",
        "worker-c",
        json!({"operation":"bind","commission":"main-duty","generation":0,"session":"worker-c","reason":"Main is active","evidence":[{"reference":"fixture","observation":"Main is registered"}]}),
    );
    w.apply(
        "register-b",
        "commander",
        json!({"operation":"register","session":"worker-b","engine":"codex","provider_session":"fixture-b","label":"worker-b"}),
    );
    key(w, "worker-b");
    let grant = json!({"operation":"grant","session":"worker-b","scope":{"kind":"target","key":format!("task:{thread}")},"capabilities":["work"],"source":source,"reason":"Started as a worker for this task"});
    w.apply("worker-b-grant", "commander", grant);
    let t = w.show()["threads"][0].clone();
    w.apply(
        "assign-b",
        "worker-c",
        json!({"operation":"assign","thread":thread,"generation":t["generation"],"expected":t["basis"]["task"]["expected"],"session":"worker-b","reason":"Worker starts"}),
    );
    t
}
#[test]
fn a_pending_report_while_main_absent_reaches_the_next_main_once() {
    let (w, stand, thread) = started(vec![pane("%1", "codex", "fixture-b", "idle", json!({}))]);
    main_and_worker(&w, &thread);
    let first = stand.post(200, 0);
    stand.set(vec![pane(
        "%1",
        "codex",
        "fixture-b",
        "idle",
        json!({"latest_request": format!("Agent Company delivery {}", first["id"].as_str().unwrap())}),
    )]);
    until("the first text seen", || seen(&w, 0).then_some(()));
    let picked = w.apply(
        "pickup-b",
        "worker-b",
        json!({"operation":"take","task":thread,"expected":w.basis()}),
    );
    let after = w.show()["journal"]["tasks"][0]["state"].clone();
    let expected =
        json!({"mission_revision":1,"revision":after["revision"],"generation":after["generation"]});
    // Old main pane absent: report pends.
    stand.set(vec![pane("%1", "codex", "fixture-b", "idle", json!({}))]);
    w.apply(
        "report-b",
        "worker-b",
        json!({"operation":"report","task":thread,"expected":expected,"sortie":picked["result"]["key"],"summary":"Pending through vacancy.","evidence":[{"reference":"fixture","observation":"Checked."}]}),
    );
    stand.rounds();
    assert_eq!(stand.posts(200).len(), 1, "no typing while main absent");
    assert_eq!(
        w.show()["delivery"]["pending"],
        json!([{"count":1,"session":"worker-c","thread":thread}]),
        "pending survives vacancy"
    );
    // Rotate main: pending goes to new main once.
    w.apply(
        "register-e",
        "commander",
        json!({"operation":"register","session":"worker-e","engine":"codex","provider_session":"fixture-e","label":"worker-e"}),
    );
    key(&w, "worker-e");
    let source = w.show()["comments"][0]["source"].clone();
    w.apply(
        "revoke-main-duty",
        "commander",
        json!({"operation":"revoke_commission","commission":"main-duty","reason":"Rotate main"}),
    );
    w.apply(
        "commission-e",
        "commander",
        json!({"operation":"commission","role":"main","sessions":["worker-e"],"scope":{"kind":"company"},"capabilities":["manage"],"source":source,"reason":"New main"}),
    );
    w.apply(
        "bind-e",
        "worker-e",
        json!({"operation":"bind","commission":"commission-e","generation":0,"session":"worker-e","reason":"New main active","evidence":[{"reference":"fixture","observation":"Registered"}]}),
    );
    stand.set(vec![pane("%1", "codex", "fixture-e", "idle", json!({}))]);
    let typed = stand.post(200, 1);
    assert!(
        typed["text"]
            .as_str()
            .unwrap()
            .contains("Pending through vacancy."),
        "pending notice reaches next main once"
    );
    stand.rounds();
    assert_eq!(stand.posts(200).len(), 2, "one delivery only");
}

#[test]
fn a_gated_report_types_title_and_gate_to_main() {
    let (w, stand, thread) = started(vec![pane("%1", "codex", "fixture-b", "idle", json!({}))]);
    main_and_worker(&w, &thread);
    let first = stand.post(200, 0);
    stand.set(vec![pane(
        "%1",
        "codex",
        "fixture-b",
        "idle",
        json!({"latest_request": format!("Agent Company delivery {}", first["id"].as_str().unwrap())}),
    )]);
    until("the first text seen", || seen(&w, 0).then_some(()));
    let picked = w.apply(
        "pickup-b",
        "worker-b",
        json!({"operation":"take","task":thread,"expected":w.basis()}),
    );
    let after = w.show()["journal"]["tasks"][0]["state"].clone();
    let expected =
        json!({"mission_revision":1,"revision":after["revision"],"generation":after["generation"]});
    w.apply(
        "report-g",
        "worker-b",
        json!({"operation":"report","task":thread,"expected":expected,"sortie":picked["result"]["key"],"summary":"Gated fail.","gate":{"status":"fail","observation":"make verify failed at docs check"},"evidence":[{"reference":"fixture","observation":"Checked."}]}),
    );
    stand.set(vec![pane("%1", "codex", "fixture-c", "idle", json!({}))]);
    let typed = stand.post(200, 1);
    let text = typed["text"].as_str().unwrap();
    assert!(text.contains("gate:fail"), "gate status in notice");
    assert!(
        text.contains("make verify failed at docs check"),
        "gate observation in notice"
    );
    assert!(text.contains("title:"), "title in notice");
}

#[test]
fn a_report_notice_amend_does_not_retype() {
    let (w, stand, thread) = started(vec![pane("%1", "codex", "fixture-b", "idle", json!({}))]);
    main_and_worker(&w, &thread);
    let first = stand.post(200, 0);
    stand.set(vec![pane(
        "%1",
        "codex",
        "fixture-b",
        "idle",
        json!({"latest_request": format!("Agent Company delivery {}", first["id"].as_str().unwrap())}),
    )]);
    until("the first text seen", || seen(&w, 0).then_some(()));
    let picked = w.apply(
        "pickup-b",
        "worker-b",
        json!({"operation":"take","task":thread,"expected":w.basis()}),
    );
    let after = w.show()["journal"]["tasks"][0]["state"].clone();
    let expected =
        json!({"mission_revision":1,"revision":after["revision"],"generation":after["generation"]});
    w.apply(
        "report-b",
        "worker-b",
        json!({"operation":"report","task":thread,"expected":expected,"sortie":picked["result"]["key"],"summary":"Original summary.","evidence":[{"reference":"fixture","observation":"Checked."}]}),
    );
    stand.set(vec![pane("%1", "codex", "fixture-c", "idle", json!({}))]);
    let _typed = stand.post(200, 1);
    // Amend the notice: should not create a correction text.
    let notice = w.show()["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["body"].as_str().unwrap_or("").starts_with("Report task:"))
        .map(|c| c["id"].clone());
    assert!(notice.is_some(), "notice exists");
    w.apply(
        "amend-notice",
        "worker-b",
        json!({"operation":"amend","thread":thread,"comment":notice.unwrap(),"body":"I changed my notice."}),
    );
    stand.set(vec![pane("%1", "codex", "fixture-c", "idle", json!({}))]);
    stand.rounds();
    assert_eq!(stand.posts(200).len(), 2, "amend does not retype a notice");
}

#[test]
fn a_commander_and_main_can_write_report_task_prefix() {
    let (w, stand, thread) = started(vec![pane("%1", "codex", "fixture-b", "idle", json!({}))]);
    main_and_worker(&w, &thread);
    let first = stand.post(200, 0);
    stand.set(vec![pane(
        "%1",
        "codex",
        "fixture-b",
        "idle",
        json!({"latest_request": format!("Agent Company delivery {}", first["id"].as_str().unwrap())}),
    )]);
    until("the first text seen", || seen(&w, 0).then_some(()));
    w.apply(
        "prefix-cmd",
        "commander",
        json!({"operation":"comment","thread":thread,"body":"Report task: please summarize where this stands."}),
    );
    w.apply(
        "prefix-main",
        "worker-c",
        json!({"operation":"comment","thread":thread,"body":"Waiting task: worker-b, are you still blocked?"}),
    );
    assert!(
        w.show()["comments"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["id"] == "prefix-cmd"),
        "commander prefix comment is kept"
    );
    assert!(
        w.show()["comments"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["id"] == "prefix-main"),
        "main prefix comment is kept"
    );
}

#[test]
fn a_wait_does_not_push_to_commander_and_notice_is_not_counted_as_answer() {
    let (w, _stand, thread) = begun("codex", vec![]);
    key(&w, "worker-a");
    let source = w.show()["comments"][0]["source"].clone();
    // Device for pushes
    let devices = rusqlite::Connection::open(w.store.join("push-devices.sqlite3")).unwrap();
    devices.execute_batch("CREATE TABLE IF NOT EXISTS devices (id TEXT PRIMARY KEY, route TEXT NOT NULL, endpoint TEXT UNIQUE, decisions INTEGER NOT NULL, comments INTEGER NOT NULL); INSERT INTO devices(id,route,endpoint,decisions,comments) VALUES ('test_device_123456','overlord','https://push.example.test/sub',1,1);").unwrap();
    w.apply(
        "grant-a-solo",
        "commander",
        json!({"operation":"grant","session":"worker-a","scope":{"kind":"target","key":format!("task:{thread}")},"capabilities":["work"],"source":source,"reason":"Fixture"}),
    );
    let picked = w.apply(
        "pickup-a",
        "worker-a",
        json!({"operation":"take","task":thread,"expected":w.basis()}),
    );
    // Commander asks first; a later wait must not count as the answer.
    w.apply(
        "cmd-says",
        "commander",
        json!({"operation":"comment","thread":thread,"body":"Commander needs reply."}),
    );
    assert!(
        !w.show()["owed_replies"].as_array().unwrap().is_empty(),
        "owed before wait"
    );
    // Wait creates a notice but must not create a commander push row.
    w.apply(
        "wait-a",
        "worker-a",
        json!({"operation":"wait","task":thread,"expected":w.basis(),"sortie":picked["result"]["key"],"reason":"BLOCKED push probe.","resume_when":"main answers","uncertain":false}),
    );
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let rows: i64 = db
        .query_row("SELECT COUNT(*) FROM workspace_push_outbox", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(rows, 0, "wait notice does not create a commander push row");
    assert!(
        !w.show()["owed_replies"].as_array().unwrap().is_empty(),
        "owed remains after wait"
    );
}

#[test]
fn a_main_instruction_survives_a_relief() {
    let (w, stand, thread) = started(vec![pane("%1", "codex", "fixture-b", "idle", json!({}))]);
    main_and_worker(&w, &thread);
    let first = stand.post(200, 0);
    stand.set(vec![pane(
        "%1",
        "codex",
        "fixture-b",
        "idle",
        json!({"latest_request": format!("Agent Company delivery {}", first["id"].as_str().unwrap())}),
    )]);
    until("the first text seen", || seen(&w, 0).then_some(()));
    // Main writes while worker absent (only main present)
    stand.set(vec![pane("%1", "codex", "fixture-c", "idle", json!({}))]);
    w.apply(
        "main-instr",
        "worker-c",
        json!({"operation":"comment","thread":thread,"body":"MAIN INSTRUCTION written before the relief."}),
    );
    stand.rounds();
    assert_eq!(stand.posts(200).len(), 1, "no typing while worker absent");
    assert_eq!(
        w.show()["delivery"]["pending"],
        json!([{"count":1,"session":"worker-b","thread":thread}]),
        "pending before relief"
    );
    // Relief
    w.apply(
        "register-e",
        "commander",
        json!({"operation":"register","session":"worker-e","engine":"codex","provider_session":"fixture-e","label":"worker-e"}),
    );
    key(&w, "worker-e");
    let source = w.show()["comments"][0]["source"].clone();
    w.apply(
        "revoke-main-duty",
        "commander",
        json!({"operation":"revoke_commission","commission":"main-duty","reason":"Relieved"}),
    );
    w.apply(
        "commission-e",
        "commander",
        json!({"operation":"commission","role":"main","sessions":["worker-e"],"scope":{"kind":"company"},"capabilities":["manage"],"source":source,"reason":"New main"}),
    );
    w.apply(
        "bind-e",
        "worker-e",
        json!({"operation":"bind","commission":"commission-e","generation":0,"session":"worker-e","reason":"New main active","evidence":[{"reference":"fixture","observation":"Registered"}]}),
    );
    assert_eq!(
        w.show()["delivery"]["pending"],
        json!([{"count":1,"session":"worker-b","thread":thread}]),
        "pending survives relief"
    );
    stand.set(vec![pane("%1", "codex", "fixture-b", "idle", json!({}))]);
    let second = stand.post(200, 1);
    assert!(
        second["text"]
            .as_str()
            .unwrap()
            .contains("MAIN INSTRUCTION written before the relief."),
        "instruction still types after relief"
    );
}
#[test]
fn a_report_records_and_shows_with_thread() {
    let (w, _stand, thread) = begun("codex", vec![]);
    key(&w, "worker-a");
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("grant-a-solo", "commander", json!({"operation":"grant","session":"worker-a","scope":{"kind":"target","key":format!("task:{thread}")},"capabilities":["work"],"source":source,"reason":"Fixture"}));
    let picked = w.apply(
        "pickup-a",
        "worker-a",
        json!({"operation":"take","task":thread,"expected":w.basis()}),
    );
    let after = w.show()["journal"]["tasks"][0]["state"].clone();
    let expected =
        json!({"mission_revision":1,"revision":after["revision"],"generation":after["generation"]});
    w.apply("report-a", "worker-a", json!({"operation":"report","task":thread,"expected":expected,"sortie":picked["result"]["key"],"summary":"Recorded anyway.","evidence":[{"reference":"fixture","observation":"Checked."}]}));
    assert_eq!(
        w.show()["journal"]["tasks"][0]["reports"][0]["summary"],
        "Recorded anyway."
    );
}
