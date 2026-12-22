use super::*;

fn screen_poll(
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
    for (n, len) in [
        (0, 30usize),
        (1, 40),
        (2, 40_000),
        (3, 40_000),
        (4, 50),
        (5, 60),
    ] {
        let body = format!("sample-{n}-{}", "x".repeat(len - 9));
        w.apply(
            &format!("sample-{n}"),
            "worker-a",
            json!({"operation":"comment","thread":thread,"body":body}),
        );
    }
}

#[test]
fn the_first_refresh_without_a_cursor_delivers_full_messages_and_corrections() {
    let w = Workspace::new();
    let thread = start(&w);
    post_sample(&w, &thread);
    let original = "y".repeat(40_000);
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
            assert_eq!(first_long["body"].as_str().unwrap().chars().count(), 40_000);
            assert_eq!(
                first_long["amended"]["original"]
                    .as_str()
                    .unwrap()
                    .chars()
                    .count(),
                40_000
            );
            assert!(!rows.iter().any(|row| row["id"] == "sample-3"));
            assert_eq!(
                next_after,
                Some(first_long["sequence"].as_i64().unwrap().to_string())
            );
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
    let corrected = format!("corrected-sample-2 {}", "z".repeat(40_000));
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
            assert!(!rows.iter().any(|row| row["id"] == "sample-3"));
            let last_seq = rows.iter().find(|row| row["id"] == "sample-5").unwrap()["sequence"]
                .as_i64()
                .unwrap()
                .to_string();
            assert_eq!(
                next_after,
                Some(
                    rows.iter().find(|row| row["id"] == "sample-2").unwrap()["sequence"]
                        .as_i64()
                        .unwrap()
                        .to_string()
                )
            );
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
fn a_closed_preview_keeps_which_text_each_reply_answers() {
    let w = Workspace::new();
    let thread = start(&w);
    let say = |key: &str, actor: &str, more: Value| {
        let mut command = json!({"operation":"comment","thread":thread,"body":key});
        command
            .as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        w.apply(key, actor, command);
    };
    say("plain", "worker-a", json!({}));
    let digest = w.show()["comments"][0]["source"]["snapshot"].clone();
    say(
        "exact",
        "worker-a",
        json!({"in_reply_to":"intent","reply_digest":digest}),
    );
    let headers = [("ac-view", "board"), ("ac-refresh", "1")];
    let screen: Value =
        serde_json::from_slice(&read_headers(&w, "commander", "state", &headers).1).unwrap();
    let full = stored(&w, &thread);
    for row in screen["comments"].as_array().unwrap() {
        assert_eq!(row["preview"], true);
        for field in ["in_reply_to", "reply_digest", "responder_comment"] {
            let whole = &full[row["id"].as_str().unwrap()];
            assert_eq!(row[field], whole[field], "{field} of {}", row["id"]);
        }
    }
    let exact = full.get("exact").unwrap();
    assert_eq!(
        (&exact["in_reply_to"], &exact["reply_digest"]),
        (&json!("intent"), &digest)
    );
    assert_eq!(full["plain"]["responder_comment"], true);
}

#[test]
fn a_closed_preview_shows_that_the_commander_wrote_more_than_once() {
    let w = Workspace::new();
    start(&w);
    // The opening pair and closing pair come from sessions, with both requests between them.
    w.apply("own", "worker-a", json!({"operation":"discuss","target":{"kind":"main"},"body":"Opened by a session.","session":null}));
    let thread = "ws-own-thread";
    let say = |key: &str, actor: &str| {
        w.apply(
            key,
            actor,
            json!({"operation":"comment","thread":thread,"body":key}),
        );
    };
    say("n1", "worker-a");
    say("first-request", "commander");
    say("second-request", "commander");
    say("n2", "worker-a");
    say("n3", "worker-a");
    let headers = [("ac-view", "board"), ("ac-refresh", "1")];
    let screen: Value =
        serde_json::from_slice(&read_headers(&w, "commander", "state", &headers).1).unwrap();
    let requests = screen["comments"].as_array().unwrap().iter();
    let requests = requests.filter(|row| row["thread"] == thread && row["actor"] == "commander");
    assert_eq!(
        requests.count(),
        2,
        "one visible request would claim every later note"
    );
}

#[test]
fn a_closed_preview_is_marked_and_never_advances_a_cursor() {
    let w = Workspace::new();
    let thread = start(&w);
    let body = "q".repeat(40_000);
    w.apply(
        "closed-long",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":body}),
    );
    let (status, wire) = read_headers(
        &w,
        "commander",
        "state",
        &[("ac-view", "board"), ("ac-refresh", "1")],
    );
    assert_eq!(status, 200);
    let screen: Value = serde_json::from_slice(&wire).unwrap();
    assert!(screen.get("comment_cursors").is_none());
    assert!(screen.get("amendment_cursors").is_none());
    let row = screen["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == "closed-long")
        .unwrap();
    assert_eq!(row["preview"], true);
    assert_eq!(row["body"].as_str().unwrap().chars().count(), 513);
    let _ = thread;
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
fn the_screen_refresh_invalidates_a_partition_when_its_source_is_amended() {
    let w = Workspace::new();
    let main = start(&w);
    let view = w.show();
    let message = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == "intent")
        .unwrap();
    let length = message["body"].as_str().unwrap().len();
    w.apply(
        "claim",
        "worker-a",
        json!({"operation":"partition","thread":main,"source":"intent","digest":message["source"]["snapshot"],"previous":null,"spans":[{"start":0,"end":length,"kind":"unknown","reference":null,"reason":null}]}),
    );
    let read = || {
        let (status, wire) = read_headers(
            &w,
            "commander",
            "state",
            &[("ac-view", "board"), ("ac-refresh", "1")],
        );
        assert_eq!(status, 200);
        serde_json::from_slice::<Value>(&wire).unwrap()
    };
    assert_eq!(read()["message_partitions"][0]["current"], true);
    w.apply(
        "amend-intent",
        "commander",
        json!({"operation":"amend","thread":main,"comment":"intent","body":"A corrected input"}),
    );
    assert_eq!(read()["message_partitions"][0]["current"], false);
}

#[test]
fn many_corrections_stay_bounded_and_advance_only_contiguously() {
    let w = Workspace::new();
    let thread = start(&w);
    for n in 0..4 {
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
    for n in 0..4 {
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
            assert!(serde_json::to_vec(&screen).unwrap().len() < 300_000);
            assert!(
                !screen["comments"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|row| row["id"] == "fix-src-2")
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
