use super::*;
const SOON: Duration = Duration::from_secs(20);
const FULL_CHECK: Duration = Duration::from_secs(60);

fn own(state: &str, id: &str) -> Vec<Value> {
    let latest = json!({"latest_request":format!("Agent Company delivery {id}")});
    vec![pane("%1", "codex", OWN, state, latest)]
}
fn typed(stand: &Overlord, index: usize, what: &str, change: impl FnOnce()) -> Value {
    let from = Instant::now();
    change();
    let post = stand.post(200, index);
    let took = from.elapsed();
    assert!(took < SOON, "{what} took {took:?}");
    post
}

fn read(w: &Workspace, stand: &Overlord, index: usize, state: &str, post: &Value) {
    stand.set(own(state, post["id"].as_str().unwrap()));
    until("the text seen", || seen(w, index).then_some(()));
}

#[test]
fn a_message_a_correction_a_freed_pane_and_a_restart_are_all_typed_soon() {
    let (mut w, stand, thread) = started(vec![]);
    assert_eq!(w.show()["overlord"], "https://overlord.test");
    receiver(&w, "unmatched");
    let first = typed(&stand, 0, "a pane that appears", || stand.set(own("idle", "none")));
    read(&w, &stand, 0, "idle", &first);
    std::thread::sleep(Duration::from_secs(5));

    let second = typed(&stand, 1, "a new message", || {
        say(&w, "commander", &thread, "second");
    });
    read(&w, &stand, 1, "idle", &second);
    std::thread::sleep(Duration::from_secs(5));

    let amend = json!({"operation":"amend","thread":thread,"comment":"second","body":"corrected"});
    let third = typed(&stand, 2, "a correction", || {
        w.apply("fix", "commander", amend);
    });
    assert!(third["text"].as_str().unwrap().contains("corrected"));
    read(&w, &stand, 2, "working", &third);
    say(&w, "commander", &thread, "fourth");
    receiver(&w, "busy");
    stand.rounds();
    assert_eq!(stand.posts(200).len(), 3, "a busy pane is not typed into");
    let id = third["id"].as_str().unwrap();
    let fourth = typed(&stand, 3, "a freed pane", || stand.set(own("idle", id)));
    read(&w, &stand, 3, "working", &fourth);

    say(&w, "commander", &thread, "fifth");
    w.stop();
    let id = fourth["id"].as_str().unwrap();
    stand.set(own("idle", id));
    let fifth = typed(&stand, 4, "input waiting across a restart", || w.start());
    read(&w, &stand, 4, "idle", &fifth);
    let sixth = typed(&stand, 5, "one more message", || {
        say(&w, "commander", &thread, "sixth");
    });
    let text = sixth["text"].as_str().unwrap();
    assert!(text.contains("> sixth") && !text.contains("> fifth"), "{text}");
}

#[test]
fn a_refused_send_leaves_again_and_an_unnoticed_change_waits_only_for_the_full_check() {
    let (w, stand, thread) = started(vec![]);
    receiver(&w, "unmatched");
    stand.answers(Some((409, "agent input is not clear")));
    stand.set(own("idle", "none"));
    stand.post(409, 1);
    let first = typed(&stand, 0, "a refused text", || stand.answers(None));
    read(&w, &stand, 0, "idle", &first);
    say(&w, "commander", &thread, "second");
    let second = stand.post(200, 1);
    read(&w, &stand, 1, "idle", &second);
    std::thread::sleep(Duration::from_secs(5));
    let from = Instant::now();
    sql(&w, "DELETE FROM workspace_acknowledgements WHERE comment='second'");
    let again = stand.post(200, 2);
    assert!(again["text"].as_str().unwrap().contains("> second"));
    assert!(from.elapsed() < FULL_CHECK + SOON, "{:?}", from.elapsed());
}

#[test]
fn a_report_reaches_main_and_the_rejection_reaches_the_worker_soon() {
    let (w, stand, thread, sortie) = delivery_relief::taken_by_b();
    let ready = |session: &str| stand.set(vec![pane("%1", "codex", session, "idle", json!({}))]);
    ready("fixture-c");
    let expected = w.basis();
    let report = typed(&stand, 1, "a report", || {
        w.apply("report-b", "worker-b", json!({"operation":"report","task":thread,"expected":expected,"sortie":sortie,"summary":"Done once.","evidence":[{"reference":"fixture","observation":"Checked."}]}));
    });
    assert_eq!(report["expect_session_id"], "fixture-c");
    delivery_relief::receive(&w, &stand, 1, "fixture-c");
    ready("fixture-b");
    w.apply("reject-b", "commander", json!({"operation":"assess","task":thread,"expected":w.basis(),"report":"ws-report-b","verdict":"reject","summary":"Not yet.","evidence":[{"reference":"fixture","observation":"Counterexample: Lost input.\nRuled out by checking input."}]}));
    let verdict = typed(&stand, 2, "a rejection", || say(&w, "worker-c", &thread, "rejected-repair-it"));
    assert_eq!(verdict["expect_session_id"], "fixture-b");
    assert!(verdict["text"].as_str().unwrap().contains("rejected-repair-it"));
}
