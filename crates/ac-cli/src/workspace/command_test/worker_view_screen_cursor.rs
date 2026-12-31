use super::*;

fn screen_poll(
    w: &Workspace,
    thread: &str,
    after: Option<String>,
    amended: Option<String>,
) -> Value {
    let mut headers = vec![REFRESH, ("ac-thread", thread)];
    if let Some(after) = after.as_deref() {
        headers.push(("ac-after", after));
    }
    if let Some(amended) = amended.as_deref() {
        headers.push(("ac-after-amendment", amended));
    }
    board(w, &headers)
}

type Rows = std::collections::BTreeMap<String, Value>;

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

fn rows_of(view: &Value, thread: &str) -> Rows {
    view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["thread"] == thread)
        .map(|row| (row["id"].as_str().unwrap().to_owned(), row.clone()))
        .collect()
}

#[test]
fn every_walk_of_a_long_conversation_ends_with_each_message_and_correction_once_read() {
    let w = Workspace::new();
    let thread = start(&w);
    let long = |lead: String| format!("{lead:x<65500}");
    let amend = |n: usize, lead: &str| {
        let body = long(format!("{lead}-{n}-"));
        w.apply(
            &format!("{lead}-{n}"),
            "worker-a",
            json!({"operation":"amend","thread":thread,"comment":format!("sample-{n}"),"body":body}),
        );
    };
    let opening = rows_of(&board(&w, &[]), &thread);
    let before = opening["intent"]["sequence"].to_string();
    for n in 0..20 {
        let lead = format!("sample-{n}-");
        let long = (2..18).contains(&n).then(|| long(lead.clone()));
        w.apply(
            &format!("sample-{n}"),
            "worker-a",
            json!({"operation":"comment","thread":thread,"body":long.unwrap_or(lead)}),
        );
    }
    amend(2, "corrected");
    let walk = |mut cache: Rows, mut after: Option<String>, mut amended: Option<String>| {
        let mut screens = Vec::new();
        loop {
            let screen = screen_poll(&w, &thread, after.clone(), amended.clone());
            assert!(screen.to_string().len() < 1_250_000);
            let sent = rows_of(&screen, &thread);
            assert!(sent.values().all(|row| row["preview"] != true));
            cache.extend(sent);
            let (next_after, next_amended) = cursors(&screen, &thread);
            after = next_after.or(after);
            amended = next_amended.or(amended);
            let pending = screen["screen_pending"] == true;
            screens.push((screen, after.clone(), amended.clone()));
            if !pending {
                break;
            }
            assert!(screens.len() < 5, "no end of the walk");
        }
        let expected = rows_of(&w.show(), &thread);
        assert!(cache.keys().eq(expected.keys()));
        for (id, row) in &expected {
            assert_eq!(cache[id]["body"], row["body"], "body of {id}");
            assert_eq!(cache[id]["amended"], row["amended"], "amendment of {id}");
        }
        screens
    };
    let missing = |screen: &Value| -> Vec<usize> {
        let sent = rows_of(screen, &thread);
        let held = |n: &usize| sent.contains_key(&format!("sample-{n}"));
        (0..20).filter(|n| !held(n)).collect()
    };
    let sequence = |n: usize| {
        let rows = rows_of(&w.show(), &thread);
        Some(rows[&format!("sample-{n}")]["sequence"].to_string())
    };

    let opened = walk(Rows::new(), None, None);
    let gap = missing(&opened[0].0);
    let (first, last) = (gap[0], gap[gap.len() - 1]);
    assert!(gap.iter().copied().eq(first..=last), "one gap: {gap:?}");
    assert!(first > 0 && last < 17, "oldest and several newest: {gap:?}");
    assert_eq!(opened[0].1, sequence(first - 1));
    let resumed = walk(opening, Some(before), Some("0".to_owned()));
    let left = missing(&resumed[0].0);
    assert!(left.iter().copied().eq(left[0]..19), "in order: {left:?}");
    assert_eq!(resumed[0].1, sequence(left[0] - 1));

    let known = rows_of(&w.show(), &thread);
    let (_, after, amended) = resumed.last().unwrap().clone();
    for n in 4..20 {
        amend(n, "again");
    }
    let corrected = walk(known, after, amended);
    assert!(corrected.len() > 1, "bounded");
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
    let full = board(&w, &[]);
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
            .map(|row| json!([row["session"], row["amendments"]]))
            .collect()
    };
    assert!(readers(&poll()).is_empty());
    w.read_message("worker-a", "early", "Read this first.");
    assert_eq!(readers(&poll()), [json!(["worker-a", null])]);
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "DELETE FROM workspace_acknowledgements WHERE comment='early'",
        [],
    )
    .unwrap();
    assert!(readers(&poll()).is_empty(), "a withdrawn receipt stayed");
    w.apply("correct", "commander", json!({"operation":"amend","thread":thread,"comment":"early","body":"Read the correction."}));
    let edit = &rows_of(&poll(), &thread)["early"]["amended"];
    assert!(edit["sequence"].is_u64());
    w.apply("read-edit", "worker-a", json!({"operation":"acknowledge","thread":thread,"comment":"early","digest":edit["digest"]}));
    assert_eq!(
        readers(&poll()),
        [json!(["worker-a", [["early", edit["sequence"]]]])]
    );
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
