use super::*;

pub(super) use crate::fixture::without_messages;

pub(super) fn key(w: &Workspace, id: &str) {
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
/// Commission `session` as main and bind it, under these two request keys.
pub(super) fn install_main(w: &Workspace, session: &str, commission: &str, bind: &str) {
    let source = w.show()["comments"][0]["source"].clone();
    w.apply(
        commission,
        "commander",
        json!({"operation":"commission","role":"main","sessions":[session],"scope":{"kind":"company"},"capabilities":["manage","work","assess"],"source":source,"reason":"Main handles returned work"}),
    );
    w.apply(
        bind,
        session,
        json!({"operation":"bind","commission":commission,"generation":0,"session":session,"reason":"Main is active","evidence":[{"reference":"fixture","observation":"Main is registered"}]}),
    );
}

/// Register a Codex session `worker-X` whose provider session is `fixture-X`.
pub(super) fn register(w: &Workspace, letter: &str) {
    let id = format!("worker-{letter}");
    w.apply(
        &format!("register-{letter}"),
        "commander",
        json!({"operation":"register","session":id,"engine":"codex","provider_session":format!("fixture-{letter}"),"label":id}),
    );
    key(w, &id);
}

pub(super) fn bind_main(w: &Workspace) {
    key(w, "worker-a");
    register(w, "c");
    install_main(w, "worker-c", "main-duty", "main-binding");
}

pub(super) fn main_and_worker(w: &Workspace, thread: &str) {
    bind_main(w);
    let source = w.show()["comments"][0]["source"].clone();
    register(w, "b");
    let grant = json!({"operation":"grant","session":"worker-b","scope":{"kind":"target","key":format!("task:{thread}")},"capabilities":["work"],"source":source,"reason":"Started as a worker for this task"});
    w.apply("worker-b-grant", "commander", grant);
    let t = w.show()["threads"][0].clone();
    w.apply(
        "assign-b",
        "worker-c",
        json!({"operation":"assign","thread":thread,"generation":t["generation"],"expected":t["basis"]["task"]["expected"],"session":"worker-b","reason":"Worker starts"}),
    );
}

pub(super) fn receive(w: &Workspace, stand: &Overlord, index: usize, provider: &str) -> Value {
    let post = stand.post(200, index);
    assert_eq!(post["expect_session_id"], provider);
    assert_eq!(post["pane"], "%1");
    stand.set(vec![pane(
        "%1", "codex", provider, "idle",
        json!({"latest_request": format!("Agent Company delivery {}", post["id"].as_str().unwrap())}),
    )]);
    until("the typed request seen", || seen(w, index).then_some(()));
    post
}

// selected_exactly covers the rule. A claim leaves pending before the POST,
// so check both in one snapshot and join each to its real transport request.
// The only other typed text is main's reminder, which owed_replies selects.
pub(super) fn delivered(w: &Workspace, stand: &Overlord, expected: &[(&str, &str)]) {
    let view = w.show();
    let delivery = &view["delivery"];
    let attempts = delivery["attempts"].as_array().unwrap();
    let posts = stand.posts(200);
    assert_eq!(delivery["pending"], json!([]));
    let main = &view["main_brief"]["main_session"];
    assert!(view["owed_replies"].as_array().unwrap().iter().all(|o| o["session"] != *main));
    assert_eq!(attempts.len(), expected.len());
    assert_eq!(posts.len(), expected.len());
    for ((a, post), &(session, comment)) in attempts.iter().zip(posts).zip(expected) {
        assert_eq!(a["session"], session);
        assert_eq!(a["messages"].as_array().unwrap().len(), 1);
        assert_eq!(a["messages"][0]["id"], comment);
        assert_eq!(a["id"], post["id"]);
        assert_eq!(a["provider_session"], post["expect_session_id"]);
    }
}

/// The assigned worker has received the opening and holds this task's sortie.
pub(super) fn taken_by_b() -> (Workspace, Overlord, String, Value) {
    let (w, stand, thread) = started(vec![pane("%1", "codex", "fixture-b", "idle", json!({}))]);
    main_and_worker(&w, &thread);
    receive(&w, &stand, 0, "fixture-b");
    let picked = w.apply(
        "pickup-b",
        "worker-b",
        json!({"operation":"take","task":thread,"expected":w.basis()}),
    );
    (w, stand, thread, picked["result"]["key"].clone())
}

pub(super) fn rotate_main(w: &Workspace) {
    register(w, "e");
    w.apply(
        "revoke-main-duty",
        "commander",
        json!({"operation":"revoke_commission","commission":"main-duty","reason":"Rotate main"}),
    );
    install_main(w, "worker-e", "commission-e", "bind-e");
}

#[test]
fn a_pending_report_reaches_the_next_main_and_a_main_instruction_survives_the_relief() {
    let (w, stand, thread, sortie) = taken_by_b();
    stand.set(vec![]);
    w.apply(
        "report-b",
        "worker-b",
        json!({"operation":"report","task":thread,"expected":w.basis(),"sortie":sortie,"summary":"Pending through vacancy.","evidence":[{"reference":"fixture","observation":"Checked."}]}),
    );
    w.apply(
        "main-instr",
        "worker-c",
        json!({"operation":"comment","thread":thread,"body":"Waiting task: MAIN INSTRUCTION written before the relief."}),
    );
    stand.rounds();
    assert_eq!(stand.posts(200).len(), 1, "no typing while both are absent");
    let pending = |main: &str| {
        assert_eq!(
            without_messages(w.show()["delivery"]["pending"].clone()),
            json!([{"count":1,"session":"worker-b","thread":thread}, {"count":1,"session":main,"thread":thread}])
        );
    };
    pending("worker-c");
    rotate_main(&w);
    pending("worker-e");
    for (index, provider, words) in [
        (1, "fixture-e", ["Pending through vacancy.", "gate:not_run"]),
        (2, "fixture-b", ["> Waiting task: MAIN INSTRUCTION", "before the relief."]),
    ] {
        stand.set(vec![pane("%1", "codex", provider, "idle", json!({}))]);
        let typed = receive(&w, &stand, index, provider);
        let text = typed["text"].as_str().unwrap();
        assert!(words.iter().all(|word| text.contains(word)), "{text}");
    }
    delivered(&w, &stand, &[("worker-b", "request"), ("worker-e", "report-b"), ("worker-b", "main-instr")]);
}

#[test]
fn handoff_types_only_vacancy_input_and_never_retries_an_uncertain_attempt() {
    let (w, stand, worker_thread) = started(vec![]);
    main_and_worker(&w, &worker_thread);
    let opened = w.apply("heard","commander",json!({"operation":"discuss","target":{"kind":"main"},"body":"Previously delivered","session":null}));
    let thread = opened["result"]["thread"].as_str().unwrap();
    stand.answers(Some((500, "response problem")));
    stand.set(vec![pane("%1", "codex", "fixture-c", "idle", json!({}))]);
    let first = stand.post(500, 0);
    assert!(first["text"].as_str().unwrap().contains("Previously delivered"));
    stand.set(vec![]);
    stand.answers(None);
    until("the error recorded", || {
        w.show()["delivery"]["attempts"][0]["problem"].as_str().map(str::to_owned)
    });
    say(&w, "worker-c", thread, "previous-response");
    w.apply(
        "end",
        "commander",
        json!({"operation":"revoke_commission","commission":"main-duty","reason":"Rotation"}),
    );
    say(&w, "commander", thread, "during-vacancy");
    install_main(&w, "worker-a", "successor", "bind-a");
    let view = w.show();
    let pending = view["delivery"]["pending"].as_array().unwrap();
    let waiting = pending.iter().find(|p| p["thread"] == thread).unwrap();
    assert_eq!(waiting["commander"], json!(["during-vacancy"]));
    stand.set(vec![pane("%1", "codex", OWN, "idle", json!({}))]);
    let second = stand.post(200, 0);
    let text = second["text"].as_str().unwrap();
    assert!(text.contains("during-vacancy"), "{text}");
    assert!(!text.contains("Previously delivered") && !text.contains("previous-response"), "{text}");
    let view = w.show();
    let delivery = &view["delivery"];
    assert_eq!(delivery["attempts"][0]["id"], first["id"]);
    assert_eq!(delivery["prior_main"]["heard"]["attempt"], first["id"]);
    assert_eq!(delivery["prior_main"]["heard"]["evidence"], "sent");
    let messages = delivery["attempts"][1]["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0]["id"], "during-vacancy");
    let owed = view["owed_replies"].as_array().unwrap();
    assert!(owed.iter().any(|o| o["comment"] == "during-vacancy" && o["session"] == "worker-a"));
}

#[path = "delivery_handled.rs"]
mod delivery_handled;

#[path = "delivery_backlog.rs"]
mod delivery_backlog;
