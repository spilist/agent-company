use super::*;
#[path = "worker_view_screen_cursor.rs"]
mod cursor;
#[path = "worker_view_scoped.rs"]
mod scoped;
#[path = "worker_view_titles.rs"]
mod titles;

fn read_headers(w: &Workspace, actor: &str, route: &str, extra: &[(&str, &str)]) -> (u16, Vec<u8>) {
    let mut response = with_headers(w, actor, route, extra);
    let status = response.status().as_u16();
    let body = response.body_mut().read_to_vec().unwrap();
    (status, body)
}

fn with_headers(
    w: &Workspace,
    actor: &str,
    route: &str,
    extra: &[(&str, &str)],
) -> ureq::http::Response<ureq::Body> {
    let key = fs::read_to_string(w.credential(actor)).unwrap();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    let mut request = agent
        .get(format!("{}/api/{route}", w.endpoint))
        .header("authorization", format!("Bearer {}", key.trim()))
        .header("accept-encoding", "identity");
    for &(name, value) in extra {
        request = request.header(name, value);
    }
    request.call().unwrap()
}

#[test]
fn the_screen_refresh_is_small_does_not_grow_with_records_and_reads_no_full_snapshot() {
    small_screen("worker-a", 2_048);
}

#[test]
fn the_screen_refresh_grows_by_a_preview_for_a_message_of_the_commander() {
    small_screen("commander", 4_096);
}

#[test]
fn linked_from_reads_each_current_mention_and_the_pages() {
    let w = Workspace::new();
    w.accepted();
    w.apply("page", "worker-a", w.proposal("Recovery result", None));
    w.apply("publication", "commander", w.publish("page"));
    let say = |key: &str, body: &str| {
        w.apply(
            key,
            "commander",
            json!({"operation":"comment","thread":"ws-request-task","body":body}),
        );
    };
    say("lower", "the recovery result is not named here");
    say("named", "Read Recovery result first.");
    say("dropped", "Recovery result was named here.");
    let digest = |id: &str| {
        let shown = w.show();
        let rows = shown["comments"].as_array().unwrap();
        rows.iter().find(|c| c["id"] == id).unwrap()["source"]["snapshot"].clone()
    };
    w.apply("amended", "commander", json!({"operation":"amend","thread":"ws-request-task","comment":"dropped","body":"Nothing is named.","expected_digest":digest("dropped")}));
    let find = |query: &str| -> Vec<String> {
        let (status, body) = read_headers(&w, "commander", &format!("find?{query}"), &[]);
        assert_eq!(status, 200);
        let found: Value = serde_json::from_slice(&body).unwrap();
        let rows = found["matches"].as_array().unwrap().iter();
        rows.map(|row| {
            row["id"]
                .as_str()
                .or(row["page"].as_str())
                .unwrap()
                .to_owned()
        })
        .collect()
    };
    assert_eq!(find("text=recovery%20result"), ["lower"]);
    let linked = find("text=Recovery%20result&links=all");
    assert!(linked.contains(&"named".to_owned()), "{linked:?}");
    assert!(
        !linked.iter().any(|id| id == "lower" || id == "dropped"),
        "{linked:?}"
    );
    let content = w.proposal("Recovery result", None)["markdown"]
        .as_str()
        .unwrap()
        .to_owned();
    let word = content
        .split_whitespace()
        .last()
        .unwrap()
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_owned();
    assert_eq!(find(&format!("text={word}&links=pages")), ["publication"]);
}

fn small_screen(author: &str, growth: usize) {
    let w = Workspace::new();
    w.open();
    let thread = w.show()["threads"][0]["id"].as_str().unwrap().to_owned();
    for n in 0..12 {
        let body = format!("record-{n} {}", "x".repeat(40_000));
        w.apply(
            &format!("record-{n}"),
            author,
            json!({"operation":"comment","thread":thread,"body":body}),
        );
    }
    let started = std::time::Instant::now();
    let (full_status, full) = read_headers(&w, "commander", "state", &[("ac-view", "board")]);
    let full_time = started.elapsed();
    assert_eq!(full_status, 200);
    let started = std::time::Instant::now();
    let (screen_status, screen) = read_headers(
        &w,
        "commander",
        "state",
        &[("ac-view", "board"), ("ac-refresh", "1")],
    );
    let screen_time = started.elapsed();
    assert_eq!(screen_status, 200);
    let screen: Value = serde_json::from_slice(&screen).unwrap();
    assert_eq!(screen["screen"], true);
    let cut = format!("record-0 {}…", "x".repeat(503));
    let shown = screen["comments"].as_array().unwrap();
    assert!(
        shown
            .iter()
            .any(|c| c["body"] == cut.as_str() && c["preview"] == true)
    );
    assert_eq!(
        screen["threads"],
        serde_json::from_slice::<Value>(&full).unwrap()["threads"]
    );
    let (open_status, open) = read_headers(
        &w,
        "commander",
        "state",
        &[
            ("ac-view", "board"),
            ("ac-refresh", "1"),
            ("ac-thread", &thread),
        ],
    );
    assert_eq!(open_status, 200);
    assert!(
        open.len() + 100_000 < full.len(),
        "open conversation refresh {} full {}",
        open.len(),
        full.len()
    );
    let open: Value = serde_json::from_slice(&open).unwrap();
    let cursor = open["comment_cursors"][&thread]
        .as_str()
        .unwrap()
        .parse::<i64>()
        .unwrap();
    let large = format!("worker-large {}", "w".repeat(40_000));
    w.apply(
        "worker-large",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":large}),
    );
    let (_, follow) = read_headers(
        &w,
        "commander",
        "state",
        &[
            ("ac-view", "board"),
            ("ac-refresh", "1"),
            ("ac-thread", &thread),
            ("ac-after", &cursor.to_string()),
        ],
    );
    let follow: Value = serde_json::from_slice(&follow).unwrap();
    assert!(
        follow["comments"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["body"]
                .as_str()
                .is_some_and(|b| b.len() > 40_000 && b.starts_with("worker-large"))),
        "the large new worker message must be in the open conversation refresh"
    );
    let full_len = full.len();
    let screen_len = serde_json::to_vec(&screen).unwrap().len();
    assert!(
        screen_len * 4 < full_len,
        "screen {screen_len} full {full_len}"
    );
    eprintln!(
        "board {full_len} bytes in {full_time:?}; screen {screen_len} bytes in {screen_time:?}"
    );
    w.apply(
        "record-12",
        author,
        json!({"operation":"comment","thread":thread,"body":format!("record-12 {}", "x".repeat(40_000))}),
    );
    let (_, full_after) = read_headers(&w, "commander", "state", &[("ac-view", "board")]);
    let (_, screen_after) = read_headers(
        &w,
        "commander",
        "state",
        &[("ac-view", "board"), ("ac-refresh", "1")],
    );
    assert!(
        full_after.len() > full_len + 30_000,
        "{} {}",
        full_after.len(),
        full_len
    );
    assert!(
        screen_after.len() < screen_len + growth,
        "screen grew {} -> {}",
        screen_len,
        screen_after.len()
    );
    let screen_before_revisions = screen_after.len();
    let full_before_revisions = full_after.len();
    let task = w.show()["journal"]["tasks"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    for n in 0..6 {
        let shown = w.show();
        let task_row = &shown["journal"]["tasks"][0];
        let state = task_row["state"].clone();
        let mission_revision =
            task_row["revisions"].as_array().unwrap().last().unwrap()["mission_revision"].clone();
        w.apply(
            &format!("revision-{n}"),
            "commander",
            json!({
                "operation":"revise",
                "task":task,
                "expected":{
                    "mission_revision":mission_revision,
                    "revision":state["revision"],
                    "generation":state["generation"]
                },
                "title":"Recover browser intent",
                "requirements":"x".repeat(5_000),
                "consumer":"commander",
                "reason":"A growing record",
            }),
        );
    }
    let (_, full_revisions) = read_headers(&w, "commander", "state", &[("ac-view", "board")]);
    let (_, screen_revisions) = read_headers(
        &w,
        "commander",
        "state",
        &[("ac-view", "board"), ("ac-refresh", "1")],
    );
    assert!(full_revisions.len() > full_before_revisions + 20_000);
    assert!(
        screen_revisions.len() < screen_before_revisions + 2_048,
        "screen grew with task revisions {} -> {}",
        screen_before_revisions,
        screen_revisions.len()
    );

    if author == "commander" {
        return;
    }
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let id: String = db
        .query_row(
            "SELECT id FROM workspace_comments WHERE thread=?1 AND body LIKE 'record-3 %'",
            [&thread],
            |row| row.get(0),
        )
        .unwrap();
    db.execute(
        "UPDATE workspace_comments SET source='[]' WHERE id=?1",
        [&id],
    )
    .unwrap();
    assert_ne!(
        read_headers(&w, "commander", "state", &[("ac-view", "board")]).0,
        200,
        "the damaged comment must stop the whole snapshot"
    );
    let (status, refreshed) = read_headers(
        &w,
        "commander",
        "state",
        &[("ac-view", "board"), ("ac-refresh", "1")],
    );
    assert_eq!(status, 200);
    let refreshed: Value = serde_json::from_slice(&refreshed).unwrap();
    assert_eq!(refreshed["screen"], true);
}

#[test]
fn the_screen_refresh_matches_the_board_on_derived_rows_wiki_and_links() {
    let w = Workspace::new();
    w.accepted();
    let basis = || thread(&w, "ws-request-task")["basis"].clone();
    w.apply("asked", "commander", json!({"operation":"question","thread":"ws-request-task","basis":basis(),"body":"Which scope?","options":[],"respondent":"worker-a","affects":[],"supersedes":null}));
    w.apply("answered", "worker-a", json!({"operation":"answer","thread":"ws-request-task","question":"asked","basis":basis(),"body":"All of it"}));
    w.apply("proposal", "worker-a", w.proposal("Recovery result", None));
    w.apply("publication", "commander", w.publish("proposal"));
    w.apply("beside", "commander", json!({"operation":"discuss","target":{"kind":"task","id":"ws-request-task"},"body":"What changed?","session":null}));
    let _held = w.hold_revision();
    let read = |headers: &[(&str, &str)]| -> Value {
        serde_json::from_slice(&read_headers(&w, "commander", "state", headers).1).unwrap()
    };
    let full = read(&[("ac-view", "board")]);
    let screen = read(&[("ac-view", "board"), ("ac-refresh", "1")]);
    assert_eq!(screen["screen"], true);
    for key in [
        "threads",
        "goals",
        "boards",
        "waiting",
        "decisions",
        "questions",
        "home",
        "links",
        "repositories",
        "delivery",
        "conditions",
        "seat",
        "promises",
    ] {
        assert_eq!(screen[key], full[key], "{key}");
    }
    for path in [
        "/wiki/report_reviews",
        "/wiki/publications/0/current",
        "/wiki/publications/0/status",
        "/panes",
        "/read_publications",
    ] {
        assert_eq!(screen.pointer(path), full.pointer(path), "{path}");
    }
    let selected = read(&[
        ("ac-view", "board"),
        ("ac-refresh", "1"),
        ("ac-thread", "ws-request-task"),
    ]);
    assert_eq!(
        full["wiki"]["proposals"][0]["decisions"][0]["answer_body"],
        "All of it"
    );
    for path in [
        "/wiki/proposals/0/decisions",
        "/wiki/publications/0/decisions",
    ] {
        assert_eq!(selected.pointer(path), full.pointer(path), "{path}");
    }
    for view in [&full, &selected] {
        assert_eq!(view["wiki"]["publications"][0]["raised"], json!([]));
    }
    assert!(screen["journal"].get("entries").is_none());
    assert!(
        screen["journal"]["missions"][0]["revisions"][0]
            .get("intent")
            .is_none()
    );
}

#[test]
fn the_screen_only_replays_new_edits_of_the_open_thread() {
    let w = Workspace::new();
    let discuss = |session: &str| {
        w.apply(
            &format!("open-{session}"),
            "commander",
            json!({"operation":"discuss","target":{"kind":"session","id":session},"body":"Opening","session":session}),
        )["result"]["thread"].as_str().unwrap().to_owned()
    };
    let (thread, other) = (discuss("worker-a"), discuss("worker-b"));
    for (id, t) in [("a", &thread), ("b", &other)] {
        for n in 0..6 {
            w.apply(
                &format!("{id}-{n}"),
                "worker-a",
                json!({"operation":"comment","thread":t,"body":if n==3 {"x".repeat(40_000)} else {format!("row-{n}")}}),
            );
        }
    }
    let amend = |key: &str, t: &str, comment: &str, body: &str| {
        w.apply(
            key,
            "worker-a",
            json!({"operation":"amend","thread":t,"comment":comment,"body":body}),
        );
    };
    let board = [("ac-view", "board")];
    let read = |route: &str, headers: &[(&str, &str)]| {
        let (status, wire) = read_headers(&w, "commander", route, headers);
        assert_eq!(status, 200);
        serde_json::from_slice::<Value>(&wire).unwrap()
    };
    amend("already-read", &thread, "a-2", &"h".repeat(40_000));
    let full = read("state", &board);
    let latest = full["comments"]
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .find(|c| c["thread"] == thread)
        .unwrap()["sequence"]
        .to_string();
    assert_eq!(full["comment_cursors"][&thread], latest.as_str());
    let refresh = |cursor: &'static str| {
        [
            ("ac-view", "board"),
            ("ac-refresh", "1"),
            ("ac-thread", thread.as_str()),
            ("ac-after", latest.as_str()),
            ("ac-after-amendment", cursor),
        ]
    };
    amend("first-edit", &thread, "a-1", "transient");
    amend("latest-edit", &thread, "a-1", "corrected");
    amend("other-edit", &other, "b-1", "different thread");
    let changes = read("state", &refresh("1"));
    let contains = |view: &Value, id: &str| {
        view["comments"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["id"] == id)
    };
    let corrected: Vec<_> = changes["comments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["id"] == "a-1")
        .collect();
    assert_eq!(corrected.len(), 1);
    assert_eq!(corrected[0]["body"], "corrected");
    assert_eq!(corrected[0]["amended"]["original"], "row-1");
    assert!(!contains(&changes, "a-2") && !contains(&changes, "b-1"));
    assert_eq!(full["amendment_cursors"][&thread], "1");
    assert_eq!(changes["amendment_cursors"], json!({&thread:"3"}));
    assert_eq!(changes["comment_cursors"][&thread], latest.as_str());
    let closed = read("state", &[("ac-view", "board"), ("ac-refresh", "1")]);
    assert!(closed.get("comment_cursors").is_none() && closed.get("amendment_cursors").is_none());
    let shown = closed["comments"].as_array().unwrap();
    assert!(!shown.is_empty() && shown.iter().all(|c| c["preview"] == true));
    assert!(!contains(&read("state", &refresh("3")), "a-1"));
    let cached = |cursor: &'static str, tag: &str| {
        let mut headers = refresh(cursor).to_vec();
        headers.push(("if-none-match", tag));
        let response = with_headers(&w, "commander", "state", &headers);
        (
            response.status().as_u16(),
            response.headers()["etag"].to_str().unwrap().to_owned(),
        )
    };
    let _held = w.hold_revision();
    let (code, tag) = cached("3", "nothing");
    assert_eq!(code, 200);
    assert_eq!(cached("3", &tag).0, 304);
    assert_eq!(cached("1", &tag).0, 200);
    let scoped = read("state?session=worker-b", &refresh("0"));
    assert!(!contains(&scoped, "a-1") && contains(&scoped, "b-1"));
    assert!(scoped["amendment_cursors"].get(&thread).is_none());
}
