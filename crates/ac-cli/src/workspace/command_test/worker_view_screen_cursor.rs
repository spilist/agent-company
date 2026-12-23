use super::*;

pub(super) fn screen_poll(
    w: &Workspace,
    thread: &str,
    after: Option<String>,
    amended: Option<String>,
) -> Value {
    let mut headers = vec![
        ("ac-view", "board"),
        ("ac-refresh", "1"),
        ("ac-thread", thread),
    ];
    if let Some(after) = after.as_deref() {
        headers.push(("ac-after", after));
    }
    if let Some(amended) = amended.as_deref() {
        headers.push(("ac-after-amendment", amended));
    }
    let (status, wire) = read_headers(w, "commander", "state", &headers);
    assert_eq!(status, 200);
    serde_json::from_slice(&wire).unwrap()
}

fn cursors(screen: &Value, thread: &str) -> (Option<String>, Option<String>) {
    (
        screen["comment_cursors"][thread]
            .as_str()
            .map(str::to_owned),
        screen["amendment_cursors"][thread]
            .as_str()
            .map(str::to_owned),
    )
}

fn absorb(cache: &mut std::collections::BTreeMap<String, Value>, screen: &Value, thread: &str) {
    for row in screen["comments"].as_array().unwrap() {
        if row["thread"] == thread {
            assert_ne!(row["preview"], true, "selected row {row}");
            cache.insert(row["id"].as_str().unwrap().to_owned(), row.clone());
        }
    }
}

fn stored(w: &Workspace, thread: &str) -> std::collections::BTreeMap<String, Value> {
    w.show()["comments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["thread"] == thread)
        .map(|row| (row["id"].as_str().unwrap().to_owned(), row.clone()))
        .collect()
}

fn assert_same(
    cache: &std::collections::BTreeMap<String, Value>,
    expected: &std::collections::BTreeMap<String, Value>,
) {
    let mut got: Vec<_> = cache.keys().cloned().collect();
    let mut want: Vec<_> = expected.keys().cloned().collect();
    got.sort();
    want.sort();
    assert_eq!(got, want);
    for (id, row) in expected {
        assert_eq!(cache[id]["body"], row["body"], "body of {id}");
        assert_eq!(cache[id]["amended"], row["amended"], "amendment of {id}");
    }
}

fn post_sample(w: &Workspace, thread: &str) {
    for n in 0..20 {
        let len = if (2..18).contains(&n) { 65_500 } else { 60 };
        let body = format!("sample-{n}-{}", "x".repeat(len - 9));
        w.apply(
            &format!("sample-{n}"),
            "worker-a",
            json!({"operation":"comment","thread":thread,"body":body}),
        );
    }
}

fn last_in_order(rows: &[Value]) -> Option<String> {
    let row = |n: usize| rows.iter().find(|row| row["id"] == format!("sample-{n}"));
    let missing = (0..20).find(|n| row(*n).is_none()).unwrap();
    assert!((3..18).contains(&missing), "{missing}");
    let last = row(missing - 1).unwrap()["sequence"].as_i64().unwrap();
    Some(last.to_string())
}

#[test]
fn the_first_refresh_without_a_cursor_delivers_full_messages_and_corrections() {
    let w = Workspace::new();
    let thread = start(&w);
    post_sample(&w, &thread);
    let original = "y".repeat(65_500);
    w.apply(
        "correct-middle",
        "worker-a",
        json!({"operation":"amend","thread":thread,"comment":"sample-2","body":original}),
    );
    let expected = stored(&w, &thread);
    let mut cache = std::collections::BTreeMap::new();
    let mut after = None;
    let mut amended = None;
    for poll in 0..3 {
        let screen = screen_poll(&w, &thread, after.clone(), amended.clone());
        absorb(&mut cache, &screen, &thread);
        let (next_after, next_amended) = cursors(&screen, &thread);
        if poll == 0 {
            assert_eq!(screen["screen_pending"], true);
            let rows = screen["comments"].as_array().unwrap();
            let first_long = rows
                .iter()
                .find(|row| row["id"] == "sample-2")
                .expect("first long correction in first refresh");
            assert_eq!(first_long["body"].as_str().unwrap().chars().count(), 65_500);
            assert_eq!(
                first_long["amended"]["original"]
                    .as_str()
                    .unwrap()
                    .chars()
                    .count(),
                65_500
            );
            assert_eq!(next_after, last_in_order(rows));
        }
        after = next_after.or(after);
        amended = next_amended.or(amended);
    }
    assert_same(&cache, &expected);
    let last = screen_poll(&w, &thread, after, amended);
    absorb(&mut cache, &last, &thread);
    assert_eq!(last["screen_pending"], false);
    assert_same(&cache, &expected);
}

#[test]
fn an_existing_cursor_delivers_a_large_delta_and_middle_corrections_without_skips() {
    let w = Workspace::new();
    let thread = start(&w);
    let full: Value =
        serde_json::from_slice(&read_headers(&w, "commander", "state", &[("ac-view", "board")]).1)
            .unwrap();
    let after = full["comment_cursors"][&thread]
        .as_str()
        .unwrap()
        .to_owned();
    let mut initial = std::collections::BTreeMap::new();
    for row in full["comments"].as_array().unwrap() {
        if row["thread"] == thread {
            initial.insert(row["id"].as_str().unwrap().to_owned(), row.clone());
        }
    }
    post_sample(&w, &thread);
    let shown = w.show();
    let old = shown["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == "sample-2")
        .unwrap();
    let original = old["body"].as_str().unwrap().to_owned();
    let corrected = format!("corrected-sample-2 {}", "z".repeat(65_500));
    w.apply(
        "correct-sample-2",
        "worker-a",
        json!({"operation":"amend","thread":thread,"comment":"sample-2","body":corrected}),
    );
    let expected = stored(&w, &thread);
    let mut cache = initial;
    let mut current_after = Some(after);
    let mut amended = Some("0".to_owned());
    for poll in 0..3 {
        let screen = screen_poll(&w, &thread, current_after.clone(), amended.clone());
        absorb(&mut cache, &screen, &thread);
        let (next_after, next_amended) = cursors(&screen, &thread);
        if poll == 0 {
            assert_eq!(screen["screen_pending"], true);
            let rows = screen["comments"].as_array().unwrap();
            assert!(rows.iter().any(|row| row["id"] == "sample-0"));
            assert!(rows.iter().any(|row| row["id"] == "sample-2"));
            assert_eq!(
                rows.iter().find(|row| row["id"] == "sample-2").unwrap()["body"],
                corrected.as_str()
            );
            assert_eq!(
                rows.iter().find(|row| row["id"] == "sample-2").unwrap()["amended"]["original"],
                original.as_str()
            );
            let last_seq = rows.iter().find(|row| row["id"] == "sample-19").unwrap()["sequence"]
                .as_i64()
                .unwrap()
                .to_string();
            assert_eq!(next_after, last_in_order(rows));
            assert_ne!(next_after.as_deref(), Some(last_seq.as_str()));
        }
        current_after = next_after;
        amended = next_amended.or(amended);
    }
    assert_same(&cache, &expected);
    let last = screen_poll(&w, &thread, current_after, amended);
    absorb(&mut cache, &last, &thread);
    assert_same(&cache, &expected);
}

#[test]
fn the_screen_refresh_keeps_frame_currency_after_a_linked_cancellation() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    w.apply(
        "frame",
        "worker-a",
        json!({"operation":"frame","thread":main,"basis":thread(&w,&main)["basis"],"title":"First use","summary":"An agent interpretation, not the user's original words.","next":"Observe the actual journey and repair its cause.","attention":"owner","links":[],"evidence":[]}),
    );
    assert_eq!(thread(&w, &main)["interpretation"]["current"], true);
    w.apply(
        "cancel-task",
        "commander",
        json!({"operation":"cancel","task":task,"expected":thread(&w,&task)["basis"]["task"]["expected"],"reason":"No longer needed."}),
    );
    let (status, wire) = read_headers(
        &w,
        "commander",
        "state",
        &[("ac-view", "board"), ("ac-refresh", "1")],
    );
    assert_eq!(status, 200);
    let screen: Value = serde_json::from_slice(&wire).unwrap();
    let row = screen["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == main)
        .unwrap();
    assert_eq!(row["interpretation"]["current"], false);
}

#[test]
fn many_corrections_stay_bounded_and_advance_only_contiguously() {
    let w = Workspace::new();
    let thread = start(&w);
    for n in 0..16 {
        w.apply(
            &format!("fix-src-{n}"),
            "worker-a",
            json!({"operation":"comment","thread":thread,"body":format!("original-{n}-{}", "o".repeat(40_000))}),
        );
    }
    let full: Value =
        serde_json::from_slice(&read_headers(&w, "commander", "state", &[("ac-view", "board")]).1)
            .unwrap();
    let after = full["comment_cursors"][&thread]
        .as_str()
        .unwrap()
        .to_owned();
    for n in 0..16 {
        w.apply(
            &format!("fix-new-{n}"),
            "worker-a",
            json!({"operation":"amend","thread":thread,"comment":format!("fix-src-{n}"),"body":format!("corrected-{n}-{}", "n".repeat(40_000))}),
        );
    }
    let expected = stored(&w, &thread);
    let mut cache: std::collections::BTreeMap<String, Value> = full["comments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["thread"] == thread)
        .map(|row| (row["id"].as_str().unwrap().to_owned(), row.clone()))
        .collect();
    let mut amended = Some("0".to_owned());
    let mut first_pending = true;
    for poll in 0..3 {
        let screen = screen_poll(&w, &thread, Some(after.clone()), amended.clone());
        absorb(&mut cache, &screen, &thread);
        let (_, next_amended) = cursors(&screen, &thread);
        if poll == 0 {
            first_pending = screen["screen_pending"] == true;
            assert!(serde_json::to_vec(&screen).unwrap().len() < 1_200_000);
            assert!(
                !screen["comments"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|row| row["id"] == "fix-src-14")
            );
        }
        amended = next_amended.or(amended);
    }
    assert!(
        first_pending,
        "the first bounded correction response still has pending rows"
    );
    assert_same(&cache, &expected);
}

#[test]
fn historical_answer_rows_do_not_bypass_the_selected_budget() {
    let w = Workspace::new();
    w.accepted();
    let target = "ws-request-task".to_owned();
    for n in 0..8 {
        let basis = thread(&w, &target)["basis"].clone();
        w.apply(
            &format!("asked-{n}"),
            "commander",
            json!({"operation":"question","thread":target,"basis":basis,"body":format!("Question {n} {}", "q".repeat(40_000)),"options":[],"respondent":"worker-a","affects":[],"supersedes":null}),
        );
        let answer_basis = thread(&w, &target)["basis"].clone();
        w.apply(
            &format!("answer-{n}"),
            "worker-a",
            json!({"operation":"answer","thread":target,"basis":answer_basis,"question":format!("asked-{n}"),"body":format!("answer-{n}-{}", "a".repeat(40_000))}),
        );
    }
    w.apply("proposal", "worker-a", w.proposal("Recovery result", None));
    let full: Value =
        serde_json::from_slice(&read_headers(&w, "commander", "state", &[("ac-view", "board")]).1)
            .unwrap();
    let after = full["comment_cursors"][&target]
        .as_str()
        .unwrap()
        .to_owned();
    let screen = screen_poll(&w, &target, Some(after), Some("0".to_owned()));
    let answers = screen["comments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| {
            row["id"]
                .as_str()
                .is_some_and(|id| id.starts_with("answer-"))
        })
        .count();
    assert!(answers <= 1, "historical answers returned: {answers}");
    assert!(
        screen["questions"][0]["body"]
            .as_str()
            .unwrap()
            .chars()
            .count()
            <= 513
    );
    assert_eq!(screen["questions"][0]["body_preview"], true);
    assert!(
        screen["wiki"]["proposals"][0]["decisions"][0]["answer_body"]
            .as_str()
            .unwrap()
            .chars()
            .count()
            <= 513
    );
    assert_eq!(
        screen["wiki"]["proposals"][0]["decisions"][0]["answer_body_preview"],
        true
    );
    assert_eq!(screen["wiki"]["proposals"][0]["content_omitted"], true);
    let len = serde_json::to_vec(&screen).unwrap().len();
    assert!(len < 300_000, "response {len}");
}

#[test]
fn a_receipt_for_an_older_message_reaches_an_open_conversation_without_its_body() {
    let w = Workspace::new();
    let thread = start(&w);
    let say = |id: &str, actor: &str, body: &str| {
        w.apply(
            id,
            actor,
            json!({"operation":"comment","thread":thread,"body":body}),
        );
    };
    say("early", "commander", "Read this first.");
    say("long-1", "worker-a", &"x".repeat(40_000));
    say("long-2", "worker-a", &"x".repeat(40_000));
    let (mut after, mut amended) = (None, None);
    let mut poll = || {
        let screen = screen_poll(&w, &thread, after.clone(), amended.clone());
        let (next, edits) = cursors(&screen, &thread);
        after = next.or(after.take());
        amended = edits.or(amended.take());
        screen
    };
    while poll()["screen_pending"] == true {}
    let readers = |screen: &Value| -> Vec<Value> {
        assert_eq!(screen["message_state"]["thread"], thread);
        let rows = screen["comments"].as_array().unwrap();
        assert!(!rows.iter().any(|row| row["id"] == "early"));
        screen["message_state"]["readers"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|row| {
                row["comments"]
                    .as_array()
                    .unwrap()
                    .contains(&json!("early"))
            })
            .map(|row| row["session"].clone())
            .collect()
    };
    assert!(readers(&poll()).is_empty());
    w.read_message("worker-a", "early", "Read this first.");
    assert_eq!(readers(&poll()), [json!("worker-a")]);
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "DELETE FROM workspace_acknowledgements WHERE comment='early'",
        [],
    )
    .unwrap();
    assert!(readers(&poll()).is_empty(), "a withdrawn receipt stayed");
}

#[test]
fn a_correction_that_fits_no_remaining_budget_is_still_sent_whole_and_alone() {
    let w = Workspace::new();
    let thread = start(&w);
    let long = |lead: String| format!("{lead:x<65500}");
    for n in 0..25 {
        let lead = format!("new-{n} ");
        let body = if n < 24 {
            long(lead)
        } else {
            format!("{lead:x<60}")
        };
        w.apply(
            &format!("new-{n}"),
            "worker-a",
            json!({"operation":"comment","thread":thread,"body":body}),
        );
    }
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let sequence = |table: &str, key: &str, n: usize| -> Option<String> {
        let read = format!("SELECT sequence FROM {table} WHERE {key}='new-{n}'");
        let sequence: i64 = db.query_row(&read, [], |row| row.get(0)).unwrap();
        Some(sequence.to_string())
    };
    let comment = |n| sequence("workspace_comments", "id", n);
    let amendment = |n| sequence("workspace_amendments", "comment", n);
    let expect = |read: Option<usize>, seen: Option<usize>, fixed: usize, last: usize| {
        for n in [fixed, fixed + 1] {
            let body = long(format!("fixed-{n} "));
            w.apply(&format!("fix-{n}"), "worker-a", json!({"operation":"amend","thread":thread,"comment":format!("new-{n}"),"body":body}));
        }
        let screen = screen_poll(
            &w,
            &thread,
            read.and_then(comment),
            seen.and_then(amendment),
        );
        let rows = screen["comments"].as_array().unwrap();
        let row = |n: usize| rows.iter().find(|row| row["id"] == format!("new-{n}"));
        let whole = row(fixed).unwrap();
        assert_eq!(whole["body"], long(format!("fixed-{fixed} ")));
        assert_eq!(whole["amended"]["original"], long(format!("new-{fixed} ")));
        assert!(row(last).is_some() && row(last + 1).is_none() && row(fixed + 1).is_none());
        assert_eq!(screen["screen_pending"], true);
        assert_eq!(cursors(&screen, &thread), (comment(last), amendment(fixed)));
    };
    expect(None, None, 12, 7);
    expect(Some(5), Some(13), 2, 19);
}
