use super::*;

fn consume_first(w: &Workspace, stand: &Overlord) -> Value {
    let first = stand.post(200, 0);
    stand.set(vec![pane(
        "%1",
        "codex",
        OWN,
        "idle",
        json!({"latest_request": format!("Agent Company delivery {}", first["id"].as_str().unwrap())}),
    )]);
    until("the first text seen", || seen(w, 0).then_some(()));
    first
}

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

#[test]
fn worker_progress_comments_stay_in_the_conversation_and_never_reach_a_pane() {
    let (w, stand, thread) = started(vec![pane("%1", "codex", OWN, "idle", json!({}))]);
    key(&w, "worker-a");
    consume_first(&w, &stand);
    w.apply(
        "progress-one",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":"worker progress record"}),
    );
    w.apply(
        "progress-two",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":"a design is recorded here"}),
    );
    stand.rounds();
    assert_eq!(stand.posts(200).len(), 1, "worker progress is never typed");
    assert_eq!(
        w.show()["delivery"]["pending"],
        json!([]),
        "never counted as waiting input"
    );
    assert!(
        w.show()["comments"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["body"] == "worker progress record"),
        "the record stays readable in the conversation"
    );
    w.apply(
        "instruction",
        "commander",
        json!({"operation":"comment","thread":thread,"body":"commander instruction"}),
    );
    let second = stand.post(200, 1);
    assert!(
        second["text"]
            .as_str()
            .unwrap()
            .contains("> commander instruction"),
        "the commander path is unchanged"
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
fn a_successor_worker_does_not_receive_a_predecessors_progress_backlog() {
    let (w, stand, thread) = started(vec![pane("%1", "codex", "fixture-b", "idle", json!({}))]);
    main_and_worker(&w, &thread);
    w.apply(
        "progress-one",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":"predecessor progress record"}),
    );
    let first = stand.post(200, 0);
    assert!(
        !first["text"]
            .as_str()
            .unwrap()
            .contains("predecessor progress record"),
        "the first text already carries the commander line only"
    );
    stand.set(vec![pane(
        "%1",
        "codex",
        "fixture-b",
        "idle",
        json!({"latest_request": format!("Agent Company delivery {}", first["id"].as_str().unwrap())}),
    )]);
    until("the first text seen", || seen(&w, 0).then_some(()));
    stand.rounds();
    assert_eq!(
        stand.posts(200).len(),
        1,
        "the backlog is never typed to the successor"
    );
    assert_eq!(
        w.show()["delivery"]["pending"],
        json!([]),
        "the record is never counted as waiting input"
    );
    assert!(
        w.show()["comments"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["body"] == "predecessor progress record"),
        "the record stays readable in the conversation"
    );
}
#[test]
fn a_returned_thread_does_not_type_worker_progress_to_main() {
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
        "progress-one",
        "worker-b",
        json!({"operation":"comment","thread":thread,"body":"returned progress record"}),
    );
    let t = w.show()["threads"][0].clone();
    w.apply(
        "return-main",
        "worker-c",
        json!({"operation":"return_thread","thread":thread,"generation":t["generation"],"session":"worker-b"}),
    );
    // Return starts a new route. Only the commander request waits for main.
    assert_eq!(
        w.show()["delivery"]["pending"],
        json!([{"session":"worker-c","thread":thread,"count":1,"commander":["request"]}])
    );
    stand.set(vec![pane("%2", "codex", "fixture-c", "idle", json!({}))]);
    let returned = stand.post(200, 1);
    assert_eq!(returned["pane"], "%2");
    assert_eq!(returned["expect_session_id"], "fixture-c");
    assert!(returned["text"].as_str().unwrap().contains("> First line"));
    assert!(
        stand.posts(200).iter().all(|p| {
            !p["text"]
                .as_str()
                .unwrap()
                .contains("returned progress record")
        }),
        "returned worker progress is never typed to main"
    );
    assert_eq!(w.show()["delivery"]["pending"], json!([]));
    assert!(
        w.show()["comments"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["body"] == "returned progress record"),
        "the record stays readable in the conversation"
    );
}

#[test]
fn a_reported_worker_is_not_woken_by_progress_and_still_gets_the_commander() {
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
        json!({"operation":"report","task":thread,"expected":expected,"sortie":picked["result"]["key"],"summary":"Fixture result observed.","evidence":[{"reference":"fixture","observation":"Checked."}]}),
    );
    // Report types once to main.
    stand.set(vec![pane("%1", "codex", "fixture-c", "idle", json!({}))]);
    let typed = stand.post(200, 1);
    assert!(
        typed["text"]
            .as_str()
            .unwrap()
            .contains("Fixture result observed."),
        "report types to main"
    );
    // Progress after the report does not wake the worker nor main.
    w.apply(
        "progress-one",
        "worker-b",
        json!({"operation":"comment","thread":thread,"body":"already reported behind progress"}),
    );
    stand.rounds();
    assert_eq!(
        stand.posts(200).len(),
        2,
        "progress after the report does not wake anyone"
    );
    assert_eq!(w.show()["delivery"]["pending"], json!([]));
    // Commander still reaches the worker.
    stand.set(vec![pane("%1", "codex", "fixture-b", "idle", json!({}))]);
    w.apply(
        "instruction",
        "commander",
        json!({"operation":"comment","thread":thread,"body":"commander still reaches the worker"}),
    );
    let second = stand.post(200, 2);
    assert!(
        second["text"]
            .as_str()
            .unwrap()
            .contains("> commander still reaches the worker"),
        "commander input still types"
    );
}

#[test]
fn an_answer_to_the_current_main_question_types_but_a_non_main_question_does_not() {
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
    let asked = w.apply(
        "main-asks",
        "worker-c",
        json!({"operation":"question","thread":thread,"basis":w.show()["threads"][0]["basis"],"body":"Which boundary?","options":[],"respondent":"worker-b","affects":[],"supersedes":null}),
    )["result"]
        .clone();
    w.apply(
        "worker-answers",
        "worker-b",
        json!({"operation":"answer","thread":thread,"question":"main-asks","basis":asked["response_basis"],"body":"Whole first use"}),
    );
    stand.set(vec![pane("%1", "codex", "fixture-c", "idle", json!({}))]);
    let typed = stand.post(200, 1);
    assert!(
        typed["text"]
            .as_str()
            .unwrap()
            .contains("> Whole first use"),
        "the answer types to the current main"
    );
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("worker-b-manage", "commander", json!({"operation":"grant","session":"worker-b","scope":{"kind":"target","key":format!("task:{thread}")},"capabilities":["manage"],"source":source,"reason":"Non-main asker fixture"}));
    let asked2 = w.apply(
        "other-asks",
        "worker-b",
        json!({"operation":"question","thread":thread,"basis":w.show()["threads"][0]["basis"],"body":"Other boundary?","options":[],"respondent":"worker-a","affects":[],"supersedes":null}),
    )["result"]
        .clone();
    w.apply(
        "main-answers-other",
        "worker-a",
        json!({"operation":"answer","thread":thread,"question":"other-asks","basis":asked2["response_basis"],"body":"Installation"}),
    );
    stand.rounds();
    assert_eq!(
        stand.posts(200).len(),
        2,
        "an answer to a non-main asker is show-only"
    );
}
#[test]
fn a_wait_record_stays_visible_in_the_journal() {
    let (w, _stand, thread) = begun("codex", vec![]);
    key(&w, "worker-a");
    let source = w.show()["comments"][0]["source"].clone();
    w.apply(
        "grant-a-solo",
        "commander",
        json!({"operation":"grant","session":"worker-a","scope":{"kind":"target","key":format!("task:{thread}")},"capabilities":["work"],"source":source,"reason":"Fixture execution authority"}),
    );
    let picked = w.apply(
        "pickup",
        "worker-a",
        json!({"operation":"take","task":thread,"expected":w.basis()}),
    );
    w.apply(
        "wait-solo",
        "worker-a",
        json!({"operation":"wait","task":thread,"expected":w.basis(),"sortie":picked["result"]["key"],"reason":"Waiting for commander instruction","resume_when":"commander writes","uncertain":false}),
    );
    let task = w.show()["journal"]["tasks"][0]["reports"][0].clone();
    assert_eq!(
        task["outcome"], "waiting",
        "the wait record reaches main through show"
    );
    assert_eq!(task["summary"], "Waiting for commander instruction");
    assert_eq!(task["resume_when"], "commander writes");
}

#[test]
fn an_answer_reaches_main_while_the_worker_send_is_still_outstanding() {
    let (w, stand, thread) = started(vec![]);
    main_and_worker(&w, &thread);
    let asked = w.apply("ask-main", "worker-c", json!({
        "operation":"question","thread":thread,"basis":w.show()["threads"][0]["basis"],
        "body":"Which route?","respondent":"commander","options":[],"affects":[],"supersedes":null
    }))["result"].clone();
    let (listener, remote, slow) =
        Overlord::unreachable(vec![pane("%2", "codex", "fixture-b", "idle", json!({}))]);
    slow.holds(true);
    Overlord::run(listener, slow.clone());
    stand.set_peers(vec![json!({"name":"worker","url":remote})]);
    slow.asked();
    let start = Instant::now();
    w.apply(
        "answer-main",
        "commander",
        json!({
            "operation":"answer","thread":thread,"question":"ask-main",
            "basis":asked["response_basis"],"body":"Main route"
        }),
    );
    stand.set(vec![pane("%1", "codex", "fixture-c", "idle", json!({}))]);
    let typed = stand.post(200, 0);
    slow.holds(false);
    assert!(typed["text"].as_str().unwrap().contains("> Main route"));
    assert_eq!(typed["expect_session_id"], "fixture-c");
    let view = w.show();
    assert!(
        view["delivery"]["attempts"][0]["problem"].is_null(),
        "main must beat the worker's transport timeout"
    );
    stand.set(vec![pane(
        "%1",
        "codex",
        "fixture-c",
        "working",
        json!({"latest_request":typed["text"]}),
    )]);
    until("main received the decision", || seen(&w, 1).then_some(()));
    eprintln!(
        "decision observed with stalled worker in {:?}",
        start.elapsed()
    );
    assert!(start.elapsed() < Duration::from_secs(60));
}

#[test]
fn a_listener_lost_after_idle_before_the_post_leaves_input_pending_for_reconnect() {
    let (w, stand, _) = started(vec![]);
    let (listener, remote, peer) =
        Overlord::unreachable(vec![pane("%1", "codex", OWN, "idle", json!({}))]);
    let address = listener.local_addr().unwrap();
    stand.set_peers(vec![json!({"name":"peer","url":remote})]);
    listener.set_nonblocking(true).unwrap();
    let (stream, _) = until("the peer sessions read", || listener.accept().ok());
    drop(listener);
    peer.answer(stream);
    let first = until(
        "the result of the send after a successful idle read",
        || {
            let delivery = w.show()["delivery"].clone();
            let detail = delivery["receivers"][0]["detail"]
                .as_str()
                .unwrap_or_default();
            (detail.contains("refused") || delivery["attempts"][0]["problem"].is_string())
                .then_some(delivery)
        },
    );
    assert_eq!(first["attempts"], json!([]), "{first}");
    assert_eq!(first["pending"][0]["commander"], json!(["request"]));
    assert!(
        w.show()["comments"][0]["acknowledged_by"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    Overlord::run(TcpListener::bind(address).unwrap(), peer.clone());
    let sent = peer.post(200, 0);
    assert_eq!(sent["expect_session_id"], OWN);
    peer.set(vec![pane(
        "%1",
        "codex",
        OWN,
        "working",
        json!({"latest_request":sent["text"]}),
    )]);
    until("input seen on reconnect", || seen(&w, 0).then_some(()));
    assert_eq!(peer.posts(200).len(), 1);
}
