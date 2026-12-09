use super::*;

fn amend(thread: &str, comment: &str, body: &str) -> Value {
    json!({"operation":"amend","thread":thread,"comment":comment,"body":body})
}

#[test]
fn an_amended_message_keeps_its_original_and_reaches_a_receiver_that_held_it_once_as_a_correction()
{
    let own = || pane("%1", "codex", OWN, "idle", json!({}));
    let (w, stand, thread) = started(vec![]);
    let mut key = std::process::Command::new(env!("CARGO_BIN_EXE_ac"));
    key.args(["workspace", "key"]).arg(&w.store).arg("worker-a");
    assert!(key.output().unwrap().status.success());
    let before = w.show();
    let original = before["comments"][0].clone();
    w.reject("theirs", "worker-a", amend(&thread, "request", "Not mine"));
    w.reject(
        "same",
        "commander",
        amend(&thread, "request", original["body"].as_str().unwrap()),
    );
    w.reject(
        "elsewhere",
        "commander",
        amend("no-thread", "request", "Lost"),
    );

    w.apply(
        "fix-1",
        "commander",
        amend(&thread, "request", "Fixed first"),
    );
    let view = w.show();
    let message = &view["comments"][0];
    assert_eq!(message["body"], "Fixed first");
    assert_eq!(message["amended"]["original"], original["body"]);
    assert_eq!(message["amended"]["id"], "fix-1");
    assert_eq!(
        message["source"], original["source"],
        "the original stays the source"
    );
    assert_eq!(view["comments"].as_array().unwrap().len(), 1);
    let coverage = |view: &Value| view["threads"][0]["coverage"].clone();
    assert_eq!(coverage(&view)["count"], coverage(&before)["count"]);
    assert_ne!(
        coverage(&view)["digest"],
        coverage(&before)["digest"],
        "an amendment is new input"
    );
    assert_eq!(view["delivery"]["pending"][0]["count"], 1);

    stand.set(vec![own()]);
    let first = stand.post(200, 0);
    let text = first["text"].as_str().unwrap();
    assert!(
        text.ends_with(", message request:\n> Fixed first\n"),
        "{text}"
    );
    let view = w.show();
    assert!(view["delivery"]["attempts"][0]["messages"][0]["corrects"].is_null());
    assert_eq!(
        view["delivery"]["attempts"][0]["messages"][0]["digest"],
        view["comments"][0]["amended"]["digest"]
    );
    assert_eq!(view["comments"][0]["acknowledged_by"], json!(["worker-a"]));

    w.apply(
        "fix-2",
        "commander",
        amend(&thread, "request", "Fixed twice"),
    );
    let view = w.show();
    assert_eq!(
        view["comments"][0]["acknowledged_by"],
        json!([]),
        "the latest text is not held"
    );
    assert_eq!(view["delivery"]["pending"][0]["count"], 1);
    stand.answers(Some((409, "input box is not empty")));
    sql(&w, EXPIRE);
    stand.post(409, 0);
    stand.answers(None);
    let second = stand.post(200, 1);
    let at = w.show()["comments"][0]["amended"]["at"]
        .as_str()
        .unwrap()
        .to_owned();
    let text = second["text"].as_str().unwrap();
    let head = format!(
        ", message request, corrected by its author at {at} and replacing the text you were given:\n> Fixed twice\n"
    );
    assert!(text.ends_with(&head), "{text}");
    let view = w.show();
    let attempts = view["delivery"]["attempts"].as_array().unwrap();
    assert_eq!(attempts.len(), 2, "a refused correction leaves no attempt");
    assert_eq!(attempts[1]["messages"][0]["corrects"], 1);
    assert_eq!(view["comments"][0]["acknowledged_by"], json!(["worker-a"]));
    assert_eq!(view["delivery"]["pending"], json!([]));

    sql(&w, EXPIRE);
    stand.rounds();
    assert_eq!(stand.posts(200).len(), 2, "one amendment is one correction");

    say(&w, "worker-a", &thread, "mine");
    w.reject(
        "not-yours",
        "commander",
        amend(&thread, "mine", "Yours now"),
    );
    w.apply("fix-own", "worker-a", amend(&thread, "mine", "Mine, fixed"));
    assert_eq!(w.show()["comments"][1]["body"], "Mine, fixed");
    stand.rounds();
    assert_eq!(
        stand.posts(200).len(),
        2,
        "an author is not sent its own correction"
    );
}
