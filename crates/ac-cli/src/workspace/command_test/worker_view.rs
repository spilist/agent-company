// The narrow read of worker supervision and the full snapshot's escape hatch.
use super::*;
use std::process::Command;

fn read(w: &Workspace, actor: &str, route: &str) -> (u16, Value) {
    let key = fs::read_to_string(w.credential(actor)).unwrap();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    let mut response = agent
        .get(format!("{}/api/{route}", w.endpoint))
        .header("authorization", format!("Bearer {}", key.trim()))
        .header("accept-encoding", "identity")
        .call()
        .unwrap();
    let status = response.status().as_u16();
    let body = response.body_mut().read_to_vec().unwrap();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

fn raw_read(w: &Workspace, actor: &str, route: &str) -> (u16, Vec<u8>) {
    let key = fs::read_to_string(w.credential(actor)).unwrap();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    let mut response = agent
        .get(format!("{}/api/{route}", w.endpoint))
        .header("authorization", format!("Bearer {}", key.trim()))
        .header("accept-encoding", "identity")
        .call()
        .unwrap();
    let status = response.status().as_u16();
    let body = response.body_mut().read_to_vec().unwrap();
    (status, body)
}

fn admin_apply(w: &Workspace, key: &str, actor: &str, command: Value) {
    let path = w.directory.path().join(format!("admin-{key}.json"));
    fs::write(
        &path,
        json!({"key": key, "actor": actor, "command": command}).to_string(),
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "admin-apply"])
        .arg(&w.store)
        .arg(path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn seed_budget_records(w: &Workspace, body: usize) {
    admin_apply(
        w,
        "budget-register",
        "commander",
        json!({
            "operation": "register",
            "session": "worker-a",
            "engine": "codex",
            "provider_session": "fixture-worker-a",
            "label": "worker-a",
        }),
    );
    admin_apply(
        w,
        "budget-open",
        "commander",
        json!({
            "operation": "open",
            "title": "Budget fixture",
            "body": "x".repeat(body),
            "requirements": "Stored records cross a small read bound.",
            "session": "worker-a",
            "consumer": "commander",
        }),
    );
}

/// Every key the supervisors read, with the callers in Snapshot Reads. A key added or dropped here
/// is a decision about what they can see, so the set is exact.
const KEYS: [&str; 10] = [
    "actor",
    "conditions",
    "grants",
    "journal",
    "own_report_sequence",
    "questions",
    "schema",
    "sessions",
    "threads",
    "view",
];

#[test]
fn the_worker_read_holds_every_field_supervision_reads_exactly_as_the_snapshot_does() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    w.apply("ask", "worker-a", question(&w, &task, "commander"));
    // A revoked grant is read by name: its absence from the view would be a different answer.
    let source = w.show()["comments"][0]["source"].clone();
    w.apply(
        "worker-b-grant",
        "commander",
        json!({"operation":"grant","session":"worker-b","scope":{"kind":"company"},"capabilities":["work"],"source":source,"reason":"Fixture execution authority"}),
    );
    w.apply(
        "revoke",
        "commander",
        json!({"operation":"revoke","grant":"worker-b-grant","reason":"The worker session ended"}),
    );
    w.apply(
        "report-reading",
        "worker-a",
        json!({"operation":"observe","valid_seconds":3600,"readings":[{"subject":"Worker w exit blocked","level":"attention","summary":"A reading the supervisors compare"}]}),
    );
    // The controller's own condition reaches both reads the same way.
    fs::write(
        w.store.join("health.json"),
        json!({"service loop: x":{"summary":"down","since":"2026-12-19T00:00:00Z"}}).to_string(),
    )
    .unwrap();
    let mut sized = (0, 0);
    for actor in ["commander", "worker-a", "worker-b"] {
        let (status, full) = read(&w, actor, "state");
        let (narrow_status, narrow) = read(&w, actor, "state?workers=true");
        assert_eq!((status, narrow_status), (200, 200));
        assert_eq!(narrow["view"], "workers");
        let mut keys: Vec<_> = narrow.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        assert_eq!(
            keys.iter().collect::<Vec<_>>(),
            KEYS.iter().collect::<Vec<_>>(),
            "{actor}"
        );
        for key in [
            "actor",
            "sessions",
            "grants",
            "questions",
            "conditions",
            "own_report_sequence",
            "schema",
        ] {
            assert_eq!(narrow[key], full[key], "{actor} {key}");
        }
        assert!(!full["conditions"].as_array().unwrap().is_empty());
        assert!(!full["questions"].as_array().unwrap().is_empty());
        let revoked = |view: &Value| {
            view["grants"]
                .as_array()
                .unwrap()
                .iter()
                .find(|g| g["id"] == "worker-b-grant")
                .map(|g| g["revoked_at"].is_string())
        };
        assert_eq!(revoked(&narrow), Some(true), "{actor}");
        assert_eq!(narrow["journal"]["tasks"], full["journal"]["tasks"]);
        assert_eq!(narrow["journal"]["missions"], full["journal"]["missions"]);
        assert!(
            narrow["conditions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|c| c["session"] == "controller")
        );
        let narrow_threads = narrow["threads"].as_array().unwrap();
        // The keys supervision reads from a conversation, and the order the snapshot lists them in.
        for key in [
            "id",
            "target",
            "session",
            "route_role",
            "hold_seconds",
            "generation",
            "revision",
            "basis",
        ] {
            assert!(
                narrow_threads.iter().all(|t| t.get(key).is_some()),
                "{actor} {key}"
            );
        }
        let ids = |threads: &Value| -> Vec<Value> {
            threads
                .as_array()
                .unwrap()
                .iter()
                .map(|t| t["id"].clone())
                .collect()
        };
        assert_eq!(
            ids(&narrow["threads"]),
            ids(&full["threads"]),
            "{actor} order"
        );
        assert_eq!(
            narrow_threads.len(),
            full["threads"].as_array().unwrap().len()
        );
        for row in narrow_threads {
            let whole = full["threads"]
                .as_array()
                .unwrap()
                .iter()
                .find(|t| t["id"] == row["id"])
                .unwrap();
            for (key, value) in row.as_object().unwrap() {
                assert_eq!(&whole[key], value, "{actor} thread {} {key}", row["id"]);
            }
        }
        sized = (full.to_string().len(), narrow.to_string().len());
    }
    assert!(sized.1 < sized.0, "{sized:?}");
}

#[test]
fn the_worker_read_does_not_read_comments_wiki_or_history() {
    let w = Workspace::new();
    w.open();
    // A comment whose source cannot be decoded stops every read that projects comments.
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "UPDATE workspace_comments SET source='{}' WHERE id='request'",
        [],
    )
    .unwrap();
    let (full, _) = read(&w, "commander", "state");
    assert_ne!(full, 200, "the snapshot must read the damaged comment");
    let (narrow, view) = read(&w, "commander", "state?workers=true");
    assert_eq!(narrow, 200);
    assert_eq!(view["view"], "workers");
    assert!(
        view["journal"]["tasks"]
            .as_array()
            .is_some_and(|t| !t.is_empty())
    );
}

#[test]
fn a_reader_over_the_bound_can_leave_sections_out_and_the_answer_names_them() {
    let w = Workspace::new();
    w.open();
    let (status, whole) = read(&w, "commander", "state");
    assert_eq!(status, 200);
    assert!(whole.get("omitted").is_none());
    let (status, part) = read(&w, "commander", "state?omit=comments,wiki,nothing");
    assert_eq!(status, 200);
    assert!(part.get("comments").is_none() && part.get("wiki").is_none());
    assert_eq!(part["omitted"], json!(["comments", "wiki"]));
    assert_eq!(part["journal"]["tasks"], whole["journal"]["tasks"]);
    for refused in ["journal", "actor", "schema", "omitted", "Comments", "a.b"] {
        assert_eq!(
            read(&w, "commander", &format!("state?omit={refused}")).0,
            422,
            "{refused}"
        );
    }
    // Beside another selection `omit` is refused, not ignored.
    for other in ["workers=true", "seat=true", "task=ws-request-task"] {
        assert_eq!(
            read(&w, "commander", &format!("state?{other}&omit=comments")).0,
            422,
            "{other}"
        );
    }
    // An omitted read has its own tag: the tag of the whole read never answers it.
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    let key = fs::read_to_string(w.credential("commander")).unwrap();
    let ask = |route: &str, tag: &str| {
        let response = agent
            .get(format!("{}/api/{route}", w.endpoint))
            .header("authorization", format!("Bearer {}", key.trim()))
            .header("if-none-match", tag)
            .call()
            .unwrap();
        (
            response.status().as_u16(),
            response.headers()["etag"].to_str().unwrap().to_owned(),
        )
    };
    let (_, whole_tag) = ask("state", "none");
    let (status, omit_tag) = ask("state?omit=comments", &whole_tag);
    assert_eq!(status, 200);
    assert_ne!(whole_tag, omit_tag);
    assert_eq!(ask("state?omit=comments", &omit_tag).0, 304);
    let cli = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "show", &w.endpoint])
            .arg(w.credential("commander"))
            .args(args)
            .output()
            .unwrap()
    };
    let out = cli(&["--omit", "comments,wiki"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let printed: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(printed["omitted"], json!(["comments", "wiki"]));
    assert!(!cli(&["--omit", "Comments"]).status.success());
}

#[test]
fn a_condition_the_controller_keeps_reaches_the_board_and_a_restart_clears_it() {
    let mut w = Workspace::new();
    let file = w.store.join("health.json");
    fs::write(
        &file,
        json!({"service loop: resume waiting workers":{"summary":"could not resume; see the log","since":"2026-12-19T00:00:00Z"}}).to_string(),
    )
    .unwrap();
    let shown = |w: &Workspace| {
        let conditions = w.show()["conditions"].clone();
        conditions
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["subject"] == "service loop: resume waiting workers")
            .cloned()
    };
    let row = shown(&w).expect("the file's row is a standing condition");
    assert_eq!(row["session"], "controller");
    assert_eq!(row["level"], "attention");
    assert_eq!(row["summary"], "could not resume; see the log");
    w.stop();
    w.start();
    assert!(shown(&w).is_none());
    assert!(!file.exists());
}

#[test]
fn a_snapshot_over_half_its_bound_is_shown_on_the_board_with_its_size_and_sections() {
    let mut w = Workspace::empty();
    seed_budget_records(&w, 2000);
    fs::write(w.directory.path().join("budget-limit"), "1000").unwrap();
    w.start();
    let mut row = None;
    for _ in 0..50 {
        let (status, view) = read(&w, "commander", "state?workers=true");
        assert_eq!(status, 200);
        row = view["conditions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["subject"] == "snapshot budget")
            .cloned();
        if row.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    let row = row.expect("the budget row");
    assert_eq!(row["session"], "controller");
    assert_eq!(row["level"], "attention");
    let summary = row["summary"].as_str().unwrap();
    assert!(
        summary.starts_with("Estimated from stored records:"),
        "{summary}"
    );
    assert!(
        summary.contains("bound") && summary.contains("stored bytes") && !summary.contains("grows"),
        "{summary}"
    );
    assert!(summary.chars().count() <= 300);
    assert!(!w.store.join("snapshot-budget.log").exists());
}

#[test]
fn the_exact_sample_is_the_raw_whole_response_length() {
    let mut w = Workspace::empty();
    seed_budget_records(&w, 2000);
    fs::write(w.directory.path().join("budget-limit"), "1000").unwrap();
    w.start();
    let (status, body) = raw_read(&w, "commander", "state");
    assert_eq!(status, 200);
    let samples = fs::read_to_string(w.store.join("snapshot-budget.log")).unwrap();
    let (_, size) = samples.lines().last().unwrap().split_once(' ').unwrap();
    assert_eq!(size.parse::<usize>().unwrap(), body.len());
    let (status, view) = read(&w, "commander", "state?workers=true");
    assert_eq!(status, 200);
    let row = view["conditions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|condition| condition["subject"] == "snapshot budget")
        .expect("the exact budget row");
    let summary = row["summary"].as_str().unwrap();
    assert!(summary.starts_with("The whole snapshot is"), "{summary}");
    assert!(
        summary.contains("comments") && summary.contains("wiki"),
        "{summary}"
    );
    assert!(summary.chars().count() <= 300);
}

#[test]
fn a_damaged_comment_still_allows_the_bounded_estimate_without_an_exact_read() {
    let mut w = Workspace::empty();
    seed_budget_records(&w, 2000);
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "UPDATE workspace_comments SET source='{}' WHERE id='budget-open'",
        [],
    )
    .unwrap();
    drop(db);
    fs::write(w.directory.path().join("budget-limit"), "1000").unwrap();
    w.start();
    let full = raw_read(&w, "commander", "state");
    assert_ne!(full.0, 200, "the damaged comment must stop the snapshot");
    let mut row = None;
    for _ in 0..50 {
        let (status, view) = read(&w, "commander", "state?workers=true");
        assert_eq!(status, 200);
        row = view["conditions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|condition| condition["subject"] == "snapshot budget")
            .cloned();
        if row.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    let row = row.expect("the estimated budget row");
    let summary = row["summary"].as_str().unwrap();
    assert!(
        summary.starts_with("Estimated from stored records:"),
        "{summary}"
    );
    assert!(
        summary.contains("comments") && summary.contains("wiki"),
        "{summary}"
    );
    assert!(!w.store.join("snapshot-budget.log").exists());
}

#[test]
fn a_missing_estimate_table_is_reported_as_an_estimate_error() {
    let mut w = Workspace::empty();
    seed_budget_records(&w, 2000);
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute_batch("PRAGMA foreign_keys=OFF; DROP TABLE workspace_frames;")
        .unwrap();
    drop(db);
    fs::write(w.directory.path().join("budget-limit"), "1000").unwrap();
    w.start();
    let mut row = None;
    for _ in 0..50 {
        let (status, view) = read(&w, "commander", "state?workers=true");
        assert_eq!(status, 200);
        row = view["conditions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|condition| condition["subject"] == "snapshot budget")
            .cloned();
        if row.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    let row = row.expect("the estimate error row");
    let summary = row["summary"].as_str().unwrap();
    assert!(
        summary.starts_with("The snapshot could not be estimated:"),
        "{summary}"
    );
    assert!(summary.contains("workspace_frames"), "{summary}");
    assert!(!w.store.join("snapshot-budget.log").exists());
}

fn read_headers(w: &Workspace, actor: &str, route: &str, extra: &[(&str, &str)]) -> (u16, Vec<u8>) {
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
    let mut response = request.call().unwrap();
    let status = response.status().as_u16();
    let body = response.body_mut().read_to_vec().unwrap();
    (status, body)
}

#[test]
fn the_screen_refresh_is_small_does_not_grow_with_records_and_reads_no_full_snapshot() {
    let w = Workspace::new();
    w.open();
    let thread = w.show()["threads"][0]["id"].as_str().unwrap().to_owned();
    for n in 0..6 {
        let body = format!("record-{n} {}", "x".repeat(40_000));
        w.apply(
            &format!("record-{n}"),
            "commander",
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
    assert_eq!(
        screen["threads"],
        serde_json::from_slice::<Value>(&full).unwrap()["threads"]
    );
    // Even with the grown conversation open, the refresh is bounded and keeps only recent rows.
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
    let cursor = open["comments"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| c["sequence"].as_i64())
        .max()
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
        "record-6",
        "commander",
        json!({"operation":"comment","thread":thread,"body":format!("record-6 {}", "x".repeat(40_000))}),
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
        screen_after.len() < screen_len + 2_048,
        "screen grew {} -> {}",
        screen_len,
        screen_after.len()
    );
    // Growing task history (revisions with long requirements) grows the board but not the refresh.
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

    // A damaged old-middle comment stops the full snapshot but not the screen refresh: the
    // refresh never builds the full comment projection.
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
    w.apply("proposal", "worker-a", w.proposal("Recovery result", None));
    w.apply("publication", "commander", w.publish("proposal"));
    let (_, full) = read_headers(&w, "commander", "state", &[("ac-view", "board")]);
    let (_, screen) = read_headers(
        &w,
        "commander",
        "state",
        &[("ac-view", "board"), ("ac-refresh", "1")],
    );
    let full: Value = serde_json::from_slice(&full).unwrap();
    let screen: Value = serde_json::from_slice(&screen).unwrap();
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
    assert_eq!(
        screen["wiki"]["report_reviews"],
        full["wiki"]["report_reviews"]
    );
    assert_eq!(
        screen["wiki"]["publications"][0]["current"],
        full["wiki"]["publications"][0]["current"]
    );
    assert_eq!(
        screen["wiki"]["publications"][0]["status"],
        full["wiki"]["publications"][0]["status"]
    );
    assert!(screen["journal"].get("entries").is_none());
    assert!(
        screen["journal"]["missions"][0]["revisions"][0]
            .get("intent")
            .is_none()
    );
    assert_eq!(screen["panes"], full["panes"]);
    assert_eq!(screen["terminal_openings"], full["terminal_openings"]);
    assert_eq!(screen["read_publications"], full["read_publications"]);
}
