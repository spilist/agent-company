use super::super::super::conversation::{binding, start};
use super::*;
use std::fs;

const A: &str = "fixture-worker-a";

fn setup(path: &Path, rows: &[Value]) -> Workspace {
    let mut w = Workspace::new();
    let home = w.directory.path().join("state");
    fs::create_dir_all(&home).unwrap();
    fs::write(
        w.directory.path().join("state-home"),
        home.to_str().unwrap(),
    )
    .unwrap();
    w.stop();
    w.start();
    log(path, rows);
    import(&w, path);
    hook(&home, &[(A, path, at(1))]);
    start(&w);
    w
}

fn terminal(w: &Workspace) -> Value {
    w.show()["terminal"].clone()
}

fn named(shown: &Value, event: &str) -> Value {
    shown["statements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["event"] == event)
        .unwrap()
        .clone()
}

fn replaced(name: &str) -> (Workspace, std::path::PathBuf, Value) {
    let path = std::env::temp_dir().join(format!("{name}-{}.jsonl", std::process::id()));
    let w = setup(
        &path,
        &[
            typed(A, "a-1", 1, "Alpha words here."),
            typed(A, "a-2", 2, "Second words."),
        ],
    );
    let shown = terminal(&w);
    assert_eq!(reach_of(&shown, A)["log"], "matches", "{shown}");
    assert_eq!(reach_of(&shown, A)["captured_later"], 0, "{shown}");
    (w, path, shown)
}

#[test]
fn an_equal_length_replacement_is_flagged_and_keeps_showing_the_archived_words() {
    let (w, path, _) = replaced("same");
    log(
        &path,
        &[
            typed(A, "a-1", 1, "Omega words here."),
            typed(A, "a-2", 2, "Second words."),
        ],
    );
    let shown = terminal(&w);
    assert_eq!(reach_of(&shown, A)["log"], "changed", "{shown}");
    assert_eq!(
        reach_of(&shown, A)["captured_later"],
        Value::Null,
        "{shown}"
    );
    assert_eq!(named(&shown, "a-1")["text"], "Alpha words here.");
    fs::remove_file(&path).unwrap();
}

#[test]
fn an_edited_prefix_followed_by_growth_is_flagged_not_counted_as_new_input() {
    let (w, path, _) = replaced("grown");
    log(
        &path,
        &[
            typed(A, "a-1", 1, "Omega words here."),
            typed(A, "a-2", 2, "Second words."),
            typed(A, "a-3", 3, "Third."),
        ],
    );
    let shown = terminal(&w);
    assert_eq!(reach_of(&shown, A)["log"], "changed", "{shown}");
    assert_eq!(
        reach_of(&shown, A)["captured_later"],
        Value::Null,
        "{shown}"
    );
    fs::remove_file(&path).unwrap();
}

#[test]
fn a_shorter_replacement_is_imported_and_the_archived_words_remain() {
    let (w, path, _) = replaced("shorter");
    log(&path, &[typed(A, "b-1", 4, "A shorter log.")]);
    let shown = terminal_until(&w, &["a-1", "a-2"], &["a-1", "a-2", "b-1"]);
    assert_eq!(reach_of(&shown, A)["log"], "matches", "{shown}");
    assert_eq!(reach_of(&shown, A)["captured_later"], 0, "{shown}");
    assert_eq!(named(&shown, "b-1")["text"], "A shorter log.");
    assert_eq!(named(&shown, "a-1")["text"], "Alpha words here.");
    fs::remove_file(&path).unwrap();
}

#[test]
fn handoff_does_not_merge_equal_event_ids_or_invent_a_reply_while_main_is_absent() {
    let path = std::env::temp_dir().join(format!("transfer-{}.jsonl", std::process::id()));
    let mut w = setup(&path, &[typed(A, "same-id", 1, "Review version one.")]);
    let b = w.directory.path().join("b.jsonl");
    log(
        &b,
        &[typed("fixture-worker-b", "same-id", 3, "Version two.")],
    );
    import(&w, &b);
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    let check = |w: &Workspace| {
        let shown = w.show();
        assert_eq!(words(&shown["terminal"]), ["same-id", "same-id"]);
        assert!(shown["message_outcomes"].as_array().unwrap().is_empty());
        assert!(recent_of(w)["said"][0]["answer"].is_null());
    };
    check(&w);
    w.apply("no-main","commander",json!({"operation":"revoke_commission","commission":"commission","reason":"Synthetic pause."}));
    check(&w);
    w.stop();
    w.start();
    check(&w);
    fs::remove_file(&path).unwrap();
}
