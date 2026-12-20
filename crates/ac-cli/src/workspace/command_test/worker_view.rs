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
fn the_worker_read_skips_the_audit_trail_and_keeps_current_amendments() {
    let w = Workspace::new();
    let thread = start(&w);
    create_work(&w, &thread);
    let edit = json!({"operation":"amend","thread":thread,"comment":"intent","body":"New scope"});
    w.apply("fix", "commander", edit);
    let full = w.show();
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let damage =
        "UPDATE journal SET receipt='{}' WHERE sequence=(SELECT min(sequence) FROM journal)";
    assert_eq!(db.execute(damage, []).unwrap(), 1);
    assert_ne!(read(&w, "commander", "state").0, 200);
    let (status, view) = read(&w, "commander", "state?workers=true");
    assert_eq!(status, 200);
    let journal = &view["journal"];
    let revision = &journal["missions"][0]["revisions"][0];
    assert_eq!(revision["amended"]["id"], "fix");
    assert_eq!(journal["tasks"], full["journal"]["tasks"]);
    assert_eq!(journal["missions"], full["journal"]["missions"]);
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
    for other in ["workers=true", "seat=true", "task=ws-request-task"] {
        assert_eq!(
            read(&w, "commander", &format!("state?{other}&omit=comments")).0,
            422,
            "{other}"
        );
    }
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
