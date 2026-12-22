//! Both delivery patrols read one shared selection. These bounds are far below its full check, so
//! a change the shared selection fails to notice cannot pass by waiting for that check.
use super::*;

/// The patrol looks every two seconds; the rest is room for a loaded test machine.
const SOON: Duration = Duration::from_secs(20);
/// `backlog::FULL_CHECK`.
const FULL_CHECK: Duration = Duration::from_secs(60);

fn own(state: &str, id: &str) -> Vec<Value> {
    let latest = json!({"latest_request":format!("Agent Company delivery {id}")});
    vec![pane("%1", "codex", OWN, state, latest)]
}

/// The next text typed after `change`, and that it left soon.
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
    receiver(&w, "unmatched");
    let first = typed(&stand, 0, "a pane that appears", || stand.set(own("idle", "none")));
    read(&w, &stand, 0, "idle", &first);
    // Let both patrols settle on an empty selection before each change.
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

    // Nothing in the journal says a pane became free.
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
    stand.rounds();
    assert_eq!(stand.posts(200).len(), 5, "each text is typed once");
}

#[test]
fn a_refused_send_leaves_again_and_an_unnoticed_change_waits_only_for_the_full_check() {
    let (w, stand, thread) = started(vec![]);
    receiver(&w, "unmatched");
    // Every refused claim is withdrawn, so the next one takes the same row.
    stand.answers(Some((409, "agent input is not clear")));
    stand.set(own("idle", "none"));
    stand.post(409, 1);
    let first = typed(&stand, 0, "a refused text", || stand.answers(None));
    read(&w, &stand, 0, "idle", &first);
    say(&w, "commander", &thread, "second");
    let second = stand.post(200, 1);
    read(&w, &stand, 1, "idle", &second);
    std::thread::sleep(Duration::from_secs(5));

    // No command forgets a receipt, so nothing the shared selection watches moves.
    let from = Instant::now();
    sql(&w, "DELETE FROM workspace_acknowledgements WHERE comment='second'");
    let again = stand.post(200, 2);
    assert!(again["text"].as_str().unwrap().contains("> second"));
    assert!(from.elapsed() < FULL_CHECK + SOON, "{:?}", from.elapsed());
}
