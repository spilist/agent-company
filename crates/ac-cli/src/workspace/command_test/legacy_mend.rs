use super::*;

fn question_context(endpoint: &str, key: &str, thread: &str) -> (u16, Value) {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    let mut response = agent
        .get(format!("{endpoint}/api/question-context?thread={thread}"))
        .header("authorization", format!("Bearer {}", key.trim()))
        .call()
        .unwrap();
    let status = response.status().as_u16();
    let body: Value = response.body_mut().read_json().unwrap();
    (status, body)
}

#[test]
fn legacy_request_mend_store_stays_readable_in_show_board_and_conversation() {
    let mut w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    // Two question documents from before the removal: one still open and being
    // redone, and one already withdrawn after a redo request.
    w.apply("legacy-open", "worker-a", question(&w, &task, "commander"));
    w.apply(
        "legacy-withdrawn",
        "worker-a",
        question(&w, &main, "commander"),
    );
    w.apply(
        "legacy-withdraw",
        "commander",
        json!({"operation":"withdraw_question","thread":main,"question":"legacy-withdrawn","reason":"No longer needed."}),
    );
    // The old request_mend appended these comments under its own request key
    // and recorded the request operation below.
    w.apply(
        "legacy-request-mend-open",
        "commander",
        json!({"operation":"comment","thread":task,"body":"Redo this decision: Wording is unclear."}),
    );
    w.apply(
        "legacy-request-mend-withdrawn",
        "commander",
        json!({"operation":"comment","thread":main,"body":"Redo this decision: Keep the old reason."}),
    );
    w.stop();
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    for (id, reason) in [
        ("legacy-open", "Wording is unclear."),
        ("legacy-withdrawn", "Keep the old reason."),
    ] {
        assert_eq!(
            db.execute(
                "UPDATE workspace_questions SET document=json_set(document,'$.mending',json('true'),'$.mend_reason',json(?1)) WHERE id=?2",
                rusqlite::params![serde_json::to_string(reason).unwrap(), id],
            )
            .unwrap(),
            1
        );
    }
    for (key, question, thread, reason) in [
        (
            "legacy-request-mend-open",
            "legacy-open",
            task.as_str(),
            "Wording is unclear.",
        ),
        (
            "legacy-request-mend-withdrawn",
            "legacy-withdrawn",
            main.as_str(),
            "Keep the old reason.",
        ),
    ] {
        let request = json!({
            "key": key,
            "actor": "commander",
            "command": {
                "operation": "request_mend",
                "thread": thread,
                "question": question,
                "reason": reason,
            },
        });
        let receipt = json!({
            "key": key,
            "actor": "commander",
            "boundary": "authenticated_workspace",
            "authority": "none",
            "recorded_at": "2026-12-19T00:00:00.000Z",
            "result": {
                "id": question,
                "thread": thread,
                "state": "mending",
            },
        });
        assert_eq!(
            db.execute(
                "UPDATE workspace_requests SET request=?1,receipt=?2 WHERE key=?3",
                rusqlite::params![request.to_string(), receipt.to_string(), key],
            )
            .unwrap(),
            1
        );
    }
    let stored: String = db
        .query_row(
            "SELECT json_extract(request,'$.command.operation') FROM workspace_requests WHERE key='legacy-request-mend-open'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(stored, "request_mend");
    drop(db);
    w.start();

    // show classifies the legacy records by their ordinary flags, ignores the
    // removed mending fields, and still reads the old comments.
    let show = w.show();
    let questions = show["questions"].as_array().unwrap();
    let open = questions.iter().find(|q| q["id"] == "legacy-open").unwrap();
    assert_eq!(open["state"], "yours");
    assert_eq!(open["current"], true);
    assert!(open.get("mending").is_none() && open.get("mend_reason").is_none());
    let withdrawn = questions
        .iter()
        .find(|q| q["id"] == "legacy-withdrawn")
        .unwrap();
    assert_eq!(withdrawn["state"], "withdrawn");
    assert_eq!(withdrawn["withdrawal"]["reason"], "No longer needed.");
    assert!(withdrawn.get("mending").is_none() && withdrawn.get("mend_reason").is_none());
    let comments: Vec<_> = show["comments"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| c["body"].as_str())
        .collect();
    assert!(comments.contains(&"Redo this decision: Wording is unclear."));
    assert!(comments.contains(&"Redo this decision: Keep the old reason."));
    let decisions = show["decisions"].as_array().unwrap();
    assert!(decisions.iter().any(|d| d["question"] == "legacy-open"));
    assert!(
        !decisions
            .iter()
            .any(|d| d["question"] == "legacy-withdrawn")
    );
    let main_show = w.show_as("worker-a");
    let waiting = main_show["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["id"] == "legacy-open")
        .unwrap();
    assert_eq!(waiting["state"], "waiting");

    // The board view (AC-View: board) reads the same store without an error.
    let key = fs::read_to_string(w.credential("commander")).unwrap();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    let mut response = agent
        .get(format!("{}/api/state", w.endpoint))
        .header("authorization", format!("Bearer {}", key.trim()))
        .header("ac-view", "board")
        .call()
        .unwrap();
    assert_eq!(response.status().as_u16(), 200);
    let board: Value = response.body_mut().read_json().unwrap();
    let board_open = board["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["id"] == "legacy-open")
        .unwrap();
    assert_eq!(board_open["state"], "yours");
    assert_eq!(board_open["current"], true);

    // The conversation context read used before asking also reads it cleanly.
    let (status, context) = question_context(&w.endpoint, &key, &task);
    assert_eq!(status, 200);
    assert_eq!(context["id"], "legacy-open");
    assert_eq!(context["state"], "yours");
    let (status, context) = question_context(&w.endpoint, &key, &main);
    assert_eq!(status, 200);
    assert_eq!(context["id"], "legacy-withdrawn");
    assert_eq!(context["state"], "withdrawn");
}
