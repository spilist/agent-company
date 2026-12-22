use super::*;
use crate::success;

#[test]
fn a_task_read_keeps_its_conversation_and_sources_without_another_tasks_records() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    let other = w.apply(
        "other-matter",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"UNRELATED-TASK-BODY","session":null}),
    )["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    w.apply(
        "task-note",
        "worker-a",
        json!({"operation":"comment","thread":task,"body":"TASK-SPECIFIC-CORRECTION"}),
    );
    w.apply(
        "other-note",
        "worker-a",
        json!({"operation":"comment","thread":other,"body":"UNRELATED-COMMENT-BODY"}),
    );
    let pending_thread = w.apply(
        "unrelated-pending",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"Separate conversation","session":null}),
    )["result"]["thread"].as_str().unwrap().to_owned();
    let referenced = w.apply(
        "reference-thread",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"REFERENCED-THREAD-MESSAGE","session":null}),
    )["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest) SELECT 'pending-marker',?1,'controller','UNRELATED-PENDING-MARKER','2026-01-01T00:00:00Z',source,'marker-digest' FROM workspace_comments WHERE id='intent'",
        [&pending_thread],
    ).unwrap();
    db.execute(
        "UPDATE tasks SET document=json_set(document,'$.reference',?1) WHERE id=?2",
        rusqlite::params![format!("ac:thread:{referenced}"), task],
    )
    .unwrap();
    let mut affecting = question(&w, &other, "worker-b");
    affecting["body"] = json!("QUESTION-AFFECTING-THE-TASK");
    affecting["affects"] = json!([{"kind":"task","id":task}]);
    w.apply("task-affects", "worker-a", affecting);
    let unrelated_task = w.apply(
        "other-task",
        "commander",
        json!({"operation":"open","title":"A second task","body":"SECOND-TASK-BODY","requirements":"Stay separate.","session":"worker-b","consumer":"worker-a"}),
    )["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let read = |session: &str, command: &str| {
        let mut process = std::process::Command::new(env!("CARGO_BIN_EXE_ac"));
        process
            .args(["workspace", command, &w.endpoint])
            .arg(w.credential(session));
        if command == "task" {
            process.arg(&task);
        }
        process.output().unwrap()
    };
    super::super::super::delivery::until("main receiver", || {
        (!w.show()["main_brief"]["main_receiver"].is_null()).then_some(())
    });
    let journal = w.hold_revision();
    let task_output = read("worker-b", "task");
    let full_output = read("worker-b", "show");
    let main_read: Value = success(read("worker-a", "task"));
    journal.execute_batch("ROLLBACK").unwrap();
    let focused: Value = success(task_output.clone());
    let full: Value = serde_json::from_slice(&full_output.stdout).unwrap();
    assert!(task_output.stdout.len() < full_output.stdout.len());
    assert_eq!(
        focused["threads"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|thread| thread["target"] == json!({"kind":"task","id":task}))
            .count(),
        1
    );
    assert!(
        focused["journal"]["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["id"] == task)
    );
    assert!(
        focused["comments"]
            .as_array()
            .unwrap()
            .iter()
            .all(|comment| {
                comment["thread"] == task
                    || comment["thread"] == main
                    || comment["thread"] == referenced
            })
    );
    let mut selected = focused.clone();
    selected.as_object_mut().unwrap().remove("main_brief");
    assert!(selected.to_string().contains("TASK-SPECIFIC-CORRECTION"));
    assert!(selected.to_string().contains("REFERENCED-THREAD-MESSAGE"));
    assert!(!selected.to_string().contains("UNRELATED-TASK-BODY"));
    assert!(!selected.to_string().contains("UNRELATED-COMMENT-BODY"));
    for (key, value) in selected.as_object().unwrap() {
        assert!(
            !value.to_string().contains(&unrelated_task),
            "unrelated task leaked through {key}"
        );
    }
    assert!(
        focused["questions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|question| question["body"] == "QUESTION-AFFECTING-THE-TASK")
    );
    let (mut brief, mut whole) = (focused["main_brief"].clone(), full["main_brief"].clone());
    let stable = |brief: &Value| {
        let mut receiver = brief["main_receiver"].clone();
        assert!(receiver["observed_at"].take().is_string());
        receiver
    };
    assert_eq!(stable(&main_read["main_brief"]), stable(&whole));
    assert!(brief["main_receiver"].is_null());
    brief.as_object_mut().unwrap().remove("main_receiver");
    whole.as_object_mut().unwrap().remove("main_receiver");
    let rows = |brief: &mut Value| brief["waiting_delivery"].take().as_array().unwrap().clone();
    let (narrow, wide) = (rows(&mut brief), rows(&mut whole));
    assert_eq!(brief, whole);
    assert!(!wide.is_empty() && wide.iter().all(|row| row["messages"].is_array()));
    assert_eq!(narrow.len(), wide.len());
    for (narrow, wide) in narrow.iter().zip(&wide) {
        assert_eq!(
            narrow,
            &json!({"thread": wide["thread"], "session": wide["session"], "count": wide["count"]})
        );
    }
    let mission = focused["journal"]["tasks"][0]["mission"].as_str().unwrap();
    let goal = |view: &Value| {
        view["goals"]
            .as_array()
            .unwrap()
            .iter()
            .find(|goal| goal["mission"] == mission)
            .cloned()
            .unwrap()
    };
    assert_eq!(goal(&focused), goal(&full));
    assert_eq!(focused["decisions"], full["decisions"]);
    assert!(
        focused["interpretations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["object"] == task)
    );
    assert!(
        task_sources(&w, tempfile::tempdir().unwrap().path(), &task)["origin"]["words"]
            == "verified"
    );
    let main_read = |command: &str| {
        let mut process = std::process::Command::new(env!("CARGO_BIN_EXE_ac"));
        process
            .args(["workspace", command, &w.endpoint])
            .arg(w.credential("worker-a"));
        if command == "task" {
            process.arg(&task);
        }
        success(process.output().unwrap())
    };
    let main_task = main_read("task");
    let main_full = main_read("show");
    for (key, value) in main_task.as_object().unwrap() {
        assert!(
            !value.to_string().contains("UNRELATED-PENDING-MARKER"),
            "leaked via {key}: {value}"
        );
    }
    assert!(
        main_full["main_brief"]["waiting_delivery"]
            .to_string()
            .contains("UNRELATED-PENDING-MARKER")
    );
    assert!(
        main_task["main_brief"]["waiting_delivery"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row.as_object().unwrap().len() == 3 && row["messages"].is_null())
    );
    let commander = success(
        std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "task", &w.endpoint])
            .arg(w.credential("commander"))
            .arg(&task)
            .output()
            .unwrap(),
    );
    assert_eq!(commander["journal"]["tasks"][0]["id"], task);
    assert_eq!(commander["task"], task);
}

#[test]
fn a_session_read_still_narrows_open_work() {
    let w = Workspace::new();
    start(&w);
    let key = fs::read_to_string(w.credential("worker-a")).unwrap();
    for (name, body, session) in [
        ("mine", "A task visible to worker-a", "worker-a"),
        ("theirs", "A task for worker-b", "worker-b"),
    ] {
        w.apply(
            name,
            "commander",
            json!({"operation":"open","title":body,"body":body,"requirements":"Stay visible to its reader.","session":session,"consumer":"worker-a"}),
        );
    }
    let agent: ureq::Agent = ureq::Agent::config_builder().build().into();
    let mut response = agent
        .get(format!("{}/api/state?session=worker-a", w.endpoint))
        .header("authorization", format!("Bearer {}", key.trim()))
        .header("accept-encoding", "identity")
        .call()
        .unwrap();
    let view: Value = serde_json::from_str(&response.body_mut().read_to_string().unwrap()).unwrap();
    let titles: Vec<_> = view["main_brief"]["open_work"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|row| row["title"].as_str())
        .collect();
    assert!(titles.contains(&"A task visible to worker-a"));
    assert!(!titles.contains(&"A task for worker-b"));
}

#[test]
fn a_refused_task_read_is_not_retried() {
    use std::io::{BufRead, BufReader, Write};
    let w = Workspace::new();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}/agent-company", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream);
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            if line == "\r\n" {
                break;
            }
        }
        let mut stream = reader.into_inner();
        let body = r#"{"error":"No task"}"#;
        write!(
            stream,
            "HTTP/1.1 409 Conflict\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        listener.set_nonblocking(true).unwrap();
        std::thread::sleep(std::time::Duration::from_secs(1));
        listener.accept().is_err()
    });
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "task", &endpoint])
        .arg(w.credential("commander"))
        .arg("missing")
        .output()
        .unwrap();
    assert!(server.join().unwrap());
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("No task"));
}

#[test]
fn a_look_read_keeps_board_rows_without_the_record_bodies_it_omits() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    w.apply(
        "hidden-record",
        "worker-a",
        json!({"operation":"comment","thread":task,"body":"BODY-OMITTED-BY-LOOK"}),
    );
    w.apply(
        "promise-body",
        "worker-a",
        json!({"operation":"promise","thread":main,"source":"intent","body":"PROMISE-BODY-OMITTED-BY-LOOK","deadline":"2099-01-01T00:00:00Z"}),
    );
    w.apply(
        "look-peer-request",
        "worker-b",
        json!({"operation":"comment","thread":main,"body":"Check this boundary.","request_reply":true}),
    );
    let key = fs::read_to_string(w.credential("commander")).unwrap();
    let agent: ureq::Agent = ureq::Agent::config_builder().build().into();
    let read = |look: bool| {
        let mut request = agent
            .get(format!("{}/api/state", w.endpoint))
            .header("authorization", format!("Bearer {}", key.trim()))
            .header("accept-encoding", "identity");
        if look {
            request = request.header("ac-view", "look");
        }
        let mut response = request.call().unwrap();
        let body = response.body_mut().read_to_string().unwrap();
        (body.clone(), serde_json::from_str::<Value>(&body).unwrap())
    };
    crate::delivery::until("the first delivery observation of main", || {
        read(false).1["home"]["stalled"]["main_receiver"]
            .is_object()
            .then_some(())
    });
    let (body, view) = read(true);
    let (_, full) = read(false);
    assert!(
        view["threads"]
            .as_array()
            .unwrap()
            .iter()
            .any(|thread| thread["target"] == json!({"kind":"task","id":task}))
    );
    assert!(
        view["journal"]["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["id"] == task)
    );
    assert!(view.get("comments").is_none());
    assert!(view.get("wiki").is_none());
    for field in [
        "links",
        "stats",
        "work_sources",
        "message_outcomes",
        "message_partitions",
    ] {
        assert!(
            view.get(field).is_none(),
            "Look unexpectedly returned {field}"
        );
        assert!(
            full.get(field).is_some(),
            "Full view no longer returns {field}"
        );
    }
    assert!(!body.contains("BODY-OMITTED-BY-LOOK"));
    assert!(!body.contains("PROMISE-BODY-OMITTED-BY-LOOK"));
    assert!(view["home"]["promises"][0].get("body").is_none());
    assert_eq!(
        full["home"]["promises"][0]["body"],
        "PROMISE-BODY-OMITTED-BY-LOOK"
    );
    assert!(
        view["owed_replies"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["comment"] == "look-peer-request"),
        "Look must retain an actual reply debt"
    );
    // Every field board_lines reads must survive the projection unchanged. In particular this
    // keeps active worker and thread counts from silently becoming zero.
    for (key, value) in view.as_object().unwrap() {
        if key == "idle_offer" {
            let mut value = value.clone();
            let mut full_value = full[key].clone();
            value["observed_at"] = Value::Null;
            full_value["observed_at"] = Value::Null;
            assert_eq!(value, full_value, "{key}");
        } else if key == "journal" {
            assert_eq!(value["tasks"], full["journal"]["tasks"], "journal.tasks");
        } else if key == "main_brief" {
            for field in ["main_session", "possible_answers"] {
                assert_eq!(value[field], full["main_brief"][field], "{field}");
            }
        } else if key == "home" {
            let mut expected = full["home"].clone();
            for promise in expected["promises"].as_array_mut().into_iter().flatten() {
                promise.as_object_mut().unwrap().remove("body");
            }
            assert_eq!(value, &expected, "home");
        } else {
            assert_eq!(value, &full[key], "{key}");
        }
    }
}

#[test]
fn a_task_read_rebuilds_only_its_own_opening_words_from_a_shared_conversation() {
    let w = Workspace::new();
    let main = start(&w);
    let (mission, first) = create_work(&w, &main);
    w.apply(
        "between",
        "commander",
        json!({"operation":"comment","thread":main,"body":"WORDS-ONLY-THE-SECOND-TASK-SAW"}),
    );
    let second = w.apply("second-work", "worker-a", work(&w, &main, &mission))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let read = |task: &str| {
        success(
            std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
                .args(["workspace", "task", &w.endpoint])
                .arg(w.credential("worker-a"))
                .arg(task)
                .output()
                .unwrap(),
        )
    };
    let (a, b) = (read(&first), read(&second));
    let tasks = |view: &Value| -> Vec<String> {
        view["work_sources"]
            .as_array()
            .unwrap()
            .iter()
            .map(|source| source["task"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(tasks(&a), std::slice::from_ref(&first));
    assert_eq!(tasks(&b), std::slice::from_ref(&second));
    assert_eq!(a["work_sources"][0]["state"], "verified");
    // The live conversation stays whole; only the rebuilt historical sources narrow.
    assert!(
        !a["work_sources"]
            .to_string()
            .contains("WORDS-ONLY-THE-SECOND-TASK-SAW")
    );
    assert!(
        b["work_sources"]
            .to_string()
            .contains("WORDS-ONLY-THE-SECOND-TASK-SAW")
    );
    // The unnarrowed snapshot still carries both, so the narrowing is the task read's.
    assert_eq!(tasks(&w.show()).len(), 2);
}
