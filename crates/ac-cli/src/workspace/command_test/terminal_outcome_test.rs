use super::super::super::conversation::{binding, start, thread};
use super::*;
use std::fs;

const A: &str = "fixture-worker-a";

fn snapshot(w: &Workspace) -> String {
    rusqlite::Connection::open(w.store.join("conversations.sqlite3"))
        .unwrap()
        .query_row(
            "SELECT digest FROM snapshots WHERE session_id=?1 ORDER BY received_at DESC, rowid DESC",
            [A],
            |r| r.get(0),
        )
        .unwrap()
}

fn setup(path: &Path, rows: &[Value], main: bool) -> (Workspace, String) {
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
    let digest = snapshot(&w);
    if main {
        start(&w);
    }
    (w, digest)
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

#[test]
fn each_terminal_word_shows_the_records_that_cite_its_exact_source_and_never_an_inferred_one() {
    let path = std::env::temp_dir().join(format!("outcome-{}.jsonl", std::process::id()));
    let rows = [
        typed(A, "a-1", 1, "Open the recent work."),
        typed(A, "a-2", 2, "Open the recent work."),
    ];
    let (w, digest) = setup(&path, &rows, false);
    let main = w.apply("intent","commander",json!({"operation":"discuss","target":{"kind":"main"},"body":"Own the Recent view.","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    let source = json!({"session": A, "event": "a-1", "snapshot": digest});
    w.apply("commission","commander",json!({"operation":"commission","role":"main","sessions":["worker-a"],"scope":{"kind":"company"},"capabilities":["create","work","manage","assess","publish"],"source":source,"reason":"Fixture standing responsibility cited from a terminal word"}));
    w.apply("bind-a", "worker-a", binding(0, "worker-a"));
    w.apply("goal","worker-a",json!({"operation":"interpret","thread":main,"basis":thread(&w,&main)["basis"],"mission":null,"mission_revision":null,"title":"Recent shows terminal words","intent":"Show the terminal words with their outcomes.","source":source,"reason":"Cited from the terminal word"}));

    let shown = terminal(&w);
    let cited = named(&shown, "a-1")["outcomes"].clone();
    let kinds: Vec<_> = cited
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["work", "commissioned"], "{shown}");
    for outcome in cited.as_array().unwrap() {
        assert_eq!(outcome["snapshot"], digest, "{shown}");
        assert_eq!(outcome["verified"], json!(true), "{shown}");
    }
    assert_eq!(cited[0]["revision"], 1);
    assert_eq!(cited[0]["title"], "Recent shows terminal words");
    assert_eq!(
        named(&shown, "a-2")["outcomes"],
        json!([]),
        "identical words in another event are not the cited source: {shown}"
    );

    log(
        &path,
        &[
            rows[0].clone(),
            rows[1].clone(),
            typed(A, "a-3", 3, "A later word."),
        ],
    );
    import(&w, &path);
    rusqlite::Connection::open(w.store.join("conversations.sqlite3"))
        .unwrap()
        .execute(
            "DELETE FROM occurrences WHERE snapshot=?1 AND event_sequence=(SELECT sequence FROM events WHERE event_id='a-1')",
            [&digest],
        )
        .unwrap();
    let shown = terminal(&w);
    let lost = named(&shown, "a-1")["outcomes"].clone();
    assert_eq!(lost[0]["verified"], json!(false), "{shown}");
    assert_eq!(lost[1]["verified"], json!(false), "{shown}");
    fs::remove_file(&path).unwrap();
}

fn replaced(name: &str) -> (Workspace, std::path::PathBuf, Value) {
    let path = std::env::temp_dir().join(format!("{name}-{}.jsonl", std::process::id()));
    let (w, _) = setup(
        &path,
        &[
            typed(A, "a-1", 1, "Alpha words here."),
            typed(A, "a-2", 2, "Second words."),
        ],
        true,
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
    let shown = terminal(&w);
    assert_eq!(reach_of(&shown, A)["log"], "matches", "{shown}");
    assert_eq!(reach_of(&shown, A)["captured_later"], 0, "{shown}");
    assert_eq!(named(&shown, "b-1")["text"], "A shorter log.");
    assert_eq!(named(&shown, "a-1")["text"], "Alpha words here.");
    fs::remove_file(&path).unwrap();
}

#[test]
fn a_partial_tail_after_the_archived_bytes_is_not_a_change() {
    let path = std::env::temp_dir().join(format!("tail-{}.jsonl", std::process::id()));
    let (w, _) = setup(&path, &[typed(A, "a-1", 1, "First.")], true);
    let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
    std::io::Write::write_all(&mut file, typed(A, "a-2", 2, "Half").to_string().as_bytes())
        .unwrap();
    let shown = terminal(&w);
    assert_eq!(reach_of(&shown, A)["log"], "matches", "{shown}");
    fs::remove_file(&path).unwrap();
}
