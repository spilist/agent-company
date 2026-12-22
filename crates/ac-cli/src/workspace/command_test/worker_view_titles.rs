use super::*;

fn ends(board: &Value, thread: &str) -> (Value, Value) {
    let said: Vec<&Value> = board["comments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["thread"] == thread && c.get("landing_review").is_none_or(Value::is_null))
        .map(|c| &c["id"])
        .collect();
    let end = |id: Option<&&Value>| id.map_or(Value::Null, |id| (*id).clone());
    (end(said.first()), end(said.last()))
}

fn sql(w: &Workspace, statement: &str, values: &[&str]) {
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.busy_timeout(std::time::Duration::from_secs(10)).unwrap();
    let changed = db
        .execute(statement, rusqlite::params_from_iter(values))
        .unwrap();
    assert!(changed > 0, "{statement}");
}

#[test]
fn narrow_boards_keep_the_first_and_last_words_the_full_board_shows() {
    let w = Workspace::new();
    w.accepted();
    commission_main(&w, "commission");
    w.apply("bind-a", "worker-a", binding(0, "worker-a"));
    let discuss = |key: &str, body: &str| {
        w.apply(
            key,
            "commander",
            json!({"operation":"discuss","target":{"kind":"main"},"body":body}),
        )["result"]["thread"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let say = |key: &str, thread: &str| {
        w.apply(
            key,
            "worker-a",
            json!({"operation":"comment","thread":thread,"body":format!("Said {key}")}),
        );
    };
    let actor = |key: &str| {
        sql(
            &w,
            "UPDATE workspace_comments SET actor='controller' WHERE id=?1",
            &[key],
        )
    };
    let kind = |key: &str, kind: &str| {
        sql(
            &w,
            "UPDATE workspace_comments SET source=json_set(source,'$.kind',?2) WHERE id=?1",
            &[key, kind],
        )
    };
    let retro = discuss("retro-report", "Weekly retro is ready.");
    let reviewed = discuss("reviewed", "Please finish this.");
    let checked = discuss("checked", "Watch this goal.");
    for n in 0..6 {
        say(&format!("retro-{n}"), &retro);
        say(&format!("reviewed-{n}"), &reviewed);
        say(&format!("checked-{n}"), &checked);
        say(&format!("done-{n}"), "ws-request-task");
        if n == 1 {
            w.apply("frame", "worker-a", json!({"operation":"frame","thread":checked,"basis":thread(&w, &checked)["basis"],"title":"Goal watch","summary":"Read so far.","next":"Read on.","attention":"none","links":[],"evidence":[]}));
        }
    }
    say("premortem-check", &checked);
    for key in ["retro-report", "retro-5", "premortem-check", "done-5"] {
        actor(key);
    }
    for key in ["reviewed-3", "reviewed-4", "reviewed-5"] {
        kind(key, "landing_review");
    }
    for key in ["done-4", "done-5"] {
        kind(key, "report_notice");
    }
    let read = |extra: &[(&str, &str)]| -> Value {
        let mut headers = vec![("ac-view", "board")];
        headers.extend(extra);
        let (status, body) = read_headers(&w, "commander", "state", &headers);
        assert_eq!(status, 200);
        serde_json::from_slice(&body).unwrap()
    };
    let full = read(&[]);
    assert_eq!(
        ends(&full, &retro),
        (json!("retro-report"), json!("retro-5"))
    );
    assert_eq!(ends(&full, &reviewed).1, "reviewed-2");
    assert_eq!(ends(&full, &checked).1, "checked-5");
    assert!(
        full["comments"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["mark"] == "recent")
    );
    assert!(full["work_sources"].is_array());
    let mut wrong = Vec::new();
    for board in full["boards"]["list"].as_array().unwrap() {
        let scope = board["key"].as_str().unwrap();
        let screen = read(&[("ac-refresh", "1")]);
        let scoped = read(&[("ac-refresh", "1"), ("ac-scope", scope)]);
        for (name, view) in [("refresh", &screen), ("scoped", &scoped)] {
            assert!(view.get("work_sources").is_none(), "{name} sent it empty");
            for (list, field) in [("comments", "mark"), ("threads", "done")] {
                for row in view[list].as_array().unwrap() {
                    let rows = full[list].as_array().unwrap();
                    let whole = rows.iter().find(|whole| whole["id"] == row["id"]).unwrap();
                    if row[field] != whole[field] {
                        wrong.push(format!(
                            "{name} {field} of {}: {} instead of {}",
                            row["id"], row[field], whole[field]
                        ));
                    }
                }
            }
        }
        for id in board["threads"].as_array().unwrap() {
            let id = id.as_str().unwrap();
            for (name, view) in [("refresh", &screen), ("scoped", &scoped)] {
                let (shown, expected) = (ends(view, id), ends(&full, id));
                if shown != expected {
                    wrong.push(format!("{name} {id}: {shown:?} instead of {expected:?}"));
                }
            }
        }
        for label in scoped["labels"]["threads"].as_array().unwrap() {
            if label["id"] == retro.as_str() && label["title"] != "Weekly retro is ready." {
                wrong.push(format!("label {label}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
