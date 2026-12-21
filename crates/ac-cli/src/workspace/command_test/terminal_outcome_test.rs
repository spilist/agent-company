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
    assert_eq!(kinds, ["authority", "commissioned"], "{shown}");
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
    let shown = terminal_until(&w, |t| words(t).iter().any(|e| e == "b-1"));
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

#[test]
fn a_delegated_open_and_a_task_reading_link_distinct_terminal_events() {
    let path = std::env::temp_dir().join(format!("frame-{}.jsonl", std::process::id()));
    let rows = [
        typed(A, "standing", 1, "Manage this area."),
        typed(A, "original", 2, "Check the first result."),
        typed(A, "correction", 3, "Check the revised result."),
        typed(A, "duplicate", 4, "Check the revised result."),
    ];
    let (w, digest) = setup(&path, &rows, false);
    let source = |event: &str| json!({"session":A,"event":event,"snapshot":digest});
    w.apply("commission","commander",json!({"operation":"commission","role":"main","sessions":["worker-a"],"scope":{"kind":"company"},"capabilities":["create","work","manage","assess","publish"],"source":source("standing"),"reason":"Fixture standing responsibility"}));
    w.apply("bind-a", "worker-a", binding(0, "worker-a"));
    let opened=w.apply("delegated","worker-a",json!({"operation":"open","title":"Recheck this result","body":"A worker quoted the correction.","requirements":"Verify the revision.","session":null,"consumer":"worker-a"}));
    let task = opened["result"]["object"].as_str().unwrap();
    let shown = terminal(&w);
    assert_eq!(
        named(&shown, "standing")["outcomes"][0]["kind"],
        "authority"
    );
    assert_eq!(
        named(&shown, "standing")["outcomes"][1]["kind"],
        "commissioned"
    );
    assert_eq!(named(&shown, "original")["outcomes"], json!([]));
    let archive = rusqlite::Connection::open(w.store.join("conversations.sqlite3")).unwrap();
    let evidence = |event: &str| {
        let raw: String = archive
            .query_row(
                "SELECT event_json FROM events WHERE session_id=?1 AND event_id=?2",
                [A, event],
                |r| r.get(0),
            )
            .unwrap();
        let message: Value = serde_json::from_str(&raw).unwrap();
        let bytes = message["content"].to_string();
        let hash: String = <sha2::Sha256 as sha2::Digest>::digest(bytes.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        json!({"request_source":source(event),"content_digest":hash})
    };
    let original = evidence("original");
    let correction = evidence("correction");
    let mut wrong = evidence("duplicate");
    wrong["content_digest"] = original["content_digest"].clone();
    let mut forged = evidence("duplicate");
    forged["actor"] = json!("commander");
    let refs = [
        original,
        correction.clone(),
        correction,
        wrong,
        forged,
        source("duplicate"),
    ];
    let evidence: Vec<_> = refs
        .into_iter()
        .map(|r| json!({"reference":r.to_string(),"observation":"A worker cited this event."}))
        .collect();
    let frame = json!({"operation":"frame","thread":task,"basis":thread(&w,task)["basis"],"title":"Check the revision","summary":"An agent linked the request and its correction.","next":"Review the latest result.","attention":"owner","links":[],"evidence":evidence});
    w.apply("reading", "worker-a", frame);
    let shown = terminal(&w);
    for event in ["original", "correction"] {
        let links = named(&shown, event)["outcomes"].clone();
        assert_eq!(links.as_array().unwrap().len(), 1);
        assert_eq!(links[0]["kind"], "request_reference");
        assert_eq!(links[0]["reference"], task);
    }
    assert_eq!(named(&shown, "duplicate")["outcomes"], json!([]));
    w.apply("take","worker-a",json!({"operation":"take","task":task,"expected":thread(&w,task)["basis"]["task"]["expected"]}));
    for event in ["original", "correction"] {
        assert_eq!(
            named(&terminal(&w), event)["outcomes"][0]["kind"],
            "prior_reference"
        );
    }
    fs::remove_file(&path).unwrap();
}

#[test]
fn handoff_does_not_merge_equal_event_ids_or_invent_a_reply_while_main_is_absent() {
    let path = std::env::temp_dir().join(format!("transfer-{}.jsonl", std::process::id()));
    let b = "fixture-worker-b";
    let (mut w, digest) = setup(
        &path,
        &[
            typed(A, "standing", 1, "Manage this area."),
            typed(A, "same-id", 2, "Review version one."),
        ],
        false,
    );
    let session_b = w.directory.path().join("b.jsonl");
    log(
        &session_b,
        &[
            typed(b, "same-id", 3, "Review version two."),
            typed(b, "unlinked", 4, "Review version two."),
        ],
    );
    import(&w, &session_b);
    hook(&w.directory.path().join("state"), &[(b, &session_b, at(4))]);
    let standing = json!({"session":A,"event":"standing","snapshot":digest});
    w.apply("commission","commander",json!({"operation":"commission","role":"main","sessions":["worker-a","worker-b"],"scope":{"kind":"company"},"capabilities":["create","work","manage","assess","publish"],"source":standing,"reason":"Synthetic standing commission"}));
    w.apply("bind-a", "worker-a", binding(0, "worker-a"));
    let opened=w.apply("delegated","worker-a",json!({"operation":"open","title":"Review a version","body":"Review the latest revision.","requirements":"Preserve both versions.","session":null,"consumer":"worker-a"}));
    let task = opened["result"]["object"].as_str().unwrap();
    let archive = rusqlite::Connection::open(w.store.join("conversations.sqlite3")).unwrap();
    let evidence = |session: &str| {
        let (raw,snapshot):(String,String)=archive.query_row("SELECT e.event_json,o.snapshot FROM events e JOIN occurrences o ON e.sequence=o.event_sequence WHERE e.session_id=?1 AND e.event_id='same-id'",[session],|r| Ok((r.get(0)?,r.get(1)?))).unwrap();
        let message: Value = serde_json::from_str(&raw).unwrap();
        let content = message["content"].to_string();
        let hash: String = <sha2::Sha256 as sha2::Digest>::digest(content.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let reference = json!({"request_source":{"session":session,"event":"same-id","snapshot":snapshot},"content_digest":hash});
        json!({"reference":reference.to_string(),"observation":"Worker linked a statement."})
    };
    let frame = |w: &Workspace, session: &str| json!({"operation":"frame","thread":task,"basis":thread(w,task)["basis"],"title":"Review a version","summary":"A worker linked a version.","next":"Review this version.","attention":"owner","links":[],"evidence":[evidence(session)]});
    w.apply("read-a", "worker-a", frame(&w, A));
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    let links = |v: &Value, session: &str, event: &str| {
        v["statements"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["session"] == session && row["event"] == event)
            .unwrap()["outcomes"]
            .clone()
    };
    let before = terminal(&w);
    assert_eq!(
        links(&before, "worker-a", "same-id")[0]["kind"],
        "request_reference"
    );
    assert_eq!(links(&before, "worker-b", "same-id"), json!([]));
    w.apply("read-b", "worker-b", frame(&w, b));
    let check = |w: &Workspace| {
        let shown = terminal(w);
        assert_eq!(
            links(&shown, "worker-a", "same-id")[0]["kind"],
            "prior_reference"
        );
        assert_eq!(
            links(&shown, "worker-b", "same-id")[0]["kind"],
            "request_reference"
        );
        assert_eq!(links(&shown, "worker-b", "unlinked"), json!([]));
        assert_eq!(
            links(&shown, "worker-a", "standing")[0]["kind"],
            "authority"
        );
        assert!(w.show()["message_outcomes"].as_array().unwrap().is_empty());
    };
    check(&w);
    w.apply("no-main","commander",json!({"operation":"revoke_commission","commission":"commission","reason":"Synthetic pause."}));
    check(&w);
    w.stop();
    w.start();
    check(&w);
    fs::remove_file(&path).unwrap();
}
