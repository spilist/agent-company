use super::*;
#[path = "worker_view_screen_cursor.rs"]
mod cursor;
#[path = "worker_view_said.rs"]
mod said;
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

fn board(w: &Workspace, extra: &[(&str, &str)]) -> Value {
    let headers = [&[("ac-view", "board")], extra].concat();
    let (status, body) = read_headers(w, "commander", "state", &headers);
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
    serde_json::from_slice(&body).unwrap()
}

const REFRESH: (&str, &str) = ("ac-refresh", "1");

#[test]
fn the_screen_refresh_is_small_does_not_grow_with_records_and_reads_no_full_snapshot() {
    let w = Workspace::new();
    w.open();
    let thread = w.show()["threads"][0]["id"].as_str().unwrap().to_owned();
    for n in 0..32 {
        let body = format!("record-{n} {}", "x".repeat(40_000));
        w.apply(
            &format!("record-{n}"),
            "worker-a",
            json!({"operation":"comment","thread":thread,"body":body}),
        );
    }
    let size = |view: &Value| view.to_string().len();
    let mut full = board(&w, &[]);
    let mut screen = board(&w, &[REFRESH]);
    let cut = format!("record-0 {}…", "x".repeat(503));
    let shown = screen["comments"].as_array().unwrap();
    assert!(
        shown
            .iter()
            .any(|c| c["body"] == cut.as_str() && c["preview"] == true)
    );
    assert!(size(&screen) * 4 < size(&full));
    for (id, author, growth) in [
        ("record-32", "worker-a", 2_048),
        ("said-33", "commander", 4_096),
    ] {
        w.apply(
            id,
            author,
            json!({"operation":"comment","thread":thread,"body":format!("{id} {}", "x".repeat(40_000))}),
        );
        let after = (board(&w, &[]), board(&w, &[REFRESH]));
        assert!(size(&after.0) > size(&full) + 30_000, "{id}");
        assert!(size(&after.1) < size(&screen) + growth, "{id}");
        (full, screen) = after;
    }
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
    assert!(size(&board(&w, &[])) > size(&full) + 20_000);
    assert!(size(&board(&w, &[REFRESH])) < size(&screen) + 2_048);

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
    assert_eq!(board(&w, &[REFRESH])["screen"], true);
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
    let full = board(&w, &[]);
    let screen = board(&w, &[REFRESH]);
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
        "/wiki/publications/0/current",
        "/wiki/publications/0/status",
        "/read_publications",
    ] {
        assert_eq!(screen.pointer(path), full.pointer(path), "{path}");
    }
    let selected = board(&w, &[REFRESH, ("ac-thread", "ws-request-task")]);
    assert_eq!(
        full["wiki"]["proposals"][0]["decisions"][0]["answer_body"],
        "All of it"
    );
    for path in [
        "/wiki/report_reviews",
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
    amend("already-read", &thread, "a-2", &"h".repeat(40_000));
    let full = board(&w, &[]);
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
            REFRESH,
            ("ac-thread", thread.as_str()),
            ("ac-after", latest.as_str()),
            ("ac-after-amendment", cursor),
        ]
    };
    amend("first-edit", &thread, "a-1", "transient");
    amend("latest-edit", &thread, "a-1", "corrected");
    amend("other-edit", &other, "b-1", "different thread");
    let changes = board(&w, &refresh("1"));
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
    let closed = board(&w, &[REFRESH]);
    assert!(closed.get("comment_cursors").is_none() && closed.get("amendment_cursors").is_none());
    let shown = closed["comments"].as_array().unwrap();
    assert!(!shown.is_empty() && shown.iter().all(|c| c["preview"] == true));
    assert!(!contains(&board(&w, &refresh("3")), "a-1"));
    let cached = |cursor: &'static str, tag: &str| {
        let extra = [("ac-view", "board"), ("if-none-match", tag)];
        let headers = [&extra[..], &refresh(cursor)].concat();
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
    let headers = [&[("ac-view", "board")][..], &refresh("0")].concat();
    let scoped = read_headers(&w, "commander", "state?session=worker-b", &headers).1;
    let scoped: Value = serde_json::from_slice(&scoped).unwrap();
    assert!(!contains(&scoped, "a-1") && contains(&scoped, "b-1"));
    assert!(scoped["amendment_cursors"].get(&thread).is_none());
}
