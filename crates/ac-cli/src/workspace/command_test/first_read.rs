// The first read of a phone: the board's own rows, cut to the decisions and the menu.
use super::*;

#[test]
fn a_first_read_carries_the_decisions_and_boards_as_the_board_has_them_and_only_the_rows_they_name()
{
    let w = Workspace::new();
    let main = start(&w);
    let (mission, task) = create_work(&w, &main);
    let other = w.apply("other", "commander", json!({"operation":"discuss","target":{"kind":"main"},"body":"A separate matter","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    let mut grounded = question(&w, &task, "commander");
    grounded["about"] = json!({"kind":"thread","id":main});
    grounded["grounds"] = json!("Installation failed twice.\n\nThe last line of the grounds.");
    w.apply("first", "worker-a", grounded);
    w.apply("theirs", "worker-a", question(&w, &other, "worker-b"));
    w.apply("second", "worker-a", question(&w, &main, "commander"));
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    let read = |actor: &str, view: &str, tag: &str, query: &str| {
        let key = fs::read_to_string(w.credential(actor)).unwrap();
        let mut response = agent
            .get(format!("{}/api/state{query}", w.endpoint))
            .header("authorization", format!("Bearer {}", key.trim()))
            .header("accept-encoding", "identity")
            .header("ac-view", view)
            .header("if-none-match", tag)
            .call()
            .unwrap();
        let tag = response.headers()["etag"].to_str().unwrap().to_owned();
        let body = response.body_mut().read_to_vec().unwrap();
        (response.status().as_u16(), tag, body)
    };
    let state = |actor: &str, view: &str, tag: &str| read(actor, view, tag, "");
    let key = fs::read_to_string(w.credential("commander")).unwrap();
    let kept = agent
        .put(format!("{}/api/drafts/0f8fad5b-d9cb-469f-a165-70867728950e", w.endpoint))
        .header("authorization", format!("Bearer {}", key.trim()))
        .send_json(json!({"revision":0,"command":{"operation":"comment","thread":main,"body":"Not sent yet"}}))
        .unwrap();
    assert_eq!(kept.status().as_u16(), 200);

    let folded = agent.put(format!("{}/api/conversation-fold", w.endpoint))
        .header("authorization", format!("Bearer {}", key.trim()))
        .send_json(json!({"thread":main,"digest":thread(&w,&main)["coverage"]["digest"],"revision":0,"done":true})).unwrap();
    assert_eq!(folded.status().as_u16(), 200);
    let (_, board_tag, board) = state("commander", "board", "none");
    let (status, first_tag, bytes) = state("commander", "first", "none");
    assert_eq!(status, 200);
    assert_ne!(first_tag, board_tag);
    let board: Value = serde_json::from_slice(&board).unwrap();
    let first: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(first["view"], "first");
    assert_eq!(first["written"], 1);
    assert_eq!(first["decisions"], board["decisions"]);
    assert_eq!(first["boards"], board["boards"]);
    assert_eq!(first["repositories"], board["repositories"]);
    // The viewer's read pages belong to the board the reader draws from, never to the first read.
    assert_eq!(board["read_publications"], json!([]));
    for absent in [
        "delivery",
        "links",
        "message_outcomes",
        "message_partitions",
        "schema",
        "drafts",
        "promises",
        "work_sources",
        "owed_replies",
        "read_publications",
    ] {
        assert!(first.get(absent).is_none(), "{absent}");
        assert!(board.get(absent).is_some(), "{absent}");
    }
    let row = |kind: &str, id: &Value| {
        board[kind]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == *id)
            .unwrap()
            .clone()
    };
    // An unframed subject is named by its opening message, never a later question.
    assert_eq!(
        first["comments"],
        json!([{"thread":main,"body":row("comments", &json!("intent"))["body"]}])
    );
    let questions: Vec<_> = first["questions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|q| q["id"].clone())
        .collect();
    assert_eq!(questions, [json!("first"), json!("second")]);
    for q in first["questions"].as_array().unwrap() {
        assert_eq!(*q, row("questions", &q["id"]));
    }
    assert!(
        first["questions"][0]["grounds_html"]
            .as_str()
            .unwrap()
            .contains("The last line of the grounds.")
    );
    let threads: Vec<_> = first["threads"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["id"].as_str().unwrap().to_owned())
        .collect();
    assert!(
        threads.contains(&task) && threads.contains(&main) && !threads.contains(&other),
        "{threads:?}"
    );
    assert_eq!(row("threads", &json!(main))["done"], true);
    for t in first["threads"].as_array().unwrap() {
        assert_eq!(*t, row("threads", &t["id"]));
    }
    assert_eq!(
        first["goals"][0],
        json!({"mission":mission,"repository":"ac","title":board["goals"][0]["title"],"closed":false})
    );
    assert_eq!(first["journal"]["tasks"][0]["id"], task);
    assert_eq!(
        first["journal"]["tasks"][0]["revisions"][0],
        json!({"title":board["journal"]["tasks"][0]["revisions"][0]["title"]})
    );
    // The board's 304 never answers the first read, and the first read's own tag does.
    assert_eq!(state("commander", "first", &board_tag).0, 200);
    assert_eq!(state("commander", "board", &first_tag).0, 200);
    // Background passes may change the store between two reads; a fresh tag answers 304 when none did.
    let unchanged = (0..5).any(|_| {
        let (_, tag, _) = state("commander", "first", "none");
        state("commander", "first", &tag).0 == 304
    });
    assert!(unchanged);

    // Decisions span sessions, while their rows follow the requested session.
    let (status, selected_tag, selected) =
        read("commander", "first", &first_tag, "?session=worker-b");
    assert_eq!(status, 200);
    let selected: Value = serde_json::from_slice(&selected).unwrap();
    assert_eq!(selected["decisions"], first["decisions"]);
    assert_eq!(selected["questions"], json!([]));
    assert_eq!(selected["threads"], json!([]));
    assert_eq!(selected["written"], 1);
    let (status, _, routed) = read("commander", "first", &selected_tag, "?session=worker-a");
    assert_eq!(status, 200);
    let routed: Value = serde_json::from_slice(&routed).unwrap();
    assert_eq!(routed["questions"], first["questions"]);
    assert_eq!(routed["threads"], first["threads"]);

    let (_, _, theirs) = state("worker-b", "first", "none");
    let theirs: Value = serde_json::from_slice(&theirs).unwrap();
    assert_eq!(
        theirs["decisions"],
        json!([{"question":"theirs","thread":other,"goal":null,"repository":null}])
    );
    assert_eq!(theirs["written"], 0);
    assert_eq!(theirs["questions"].as_array().unwrap().len(), 1);

    // Exercise a stored record before any ordinary message, including a record-only thread.
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "UPDATE workspace_comments SET source=json_set(source,'$.kind','landing_review') WHERE thread=?1",
        [&main],
    ).unwrap();
    let opening = || {
        let (_, _, bytes) = state("commander", "first", "none");
        serde_json::from_slice::<Value>(&bytes).unwrap()["comments"].clone()
    };
    assert_eq!(opening(), json!([]));
    let body = r#"{"verdict":"unmarked"}"#;
    for (key, text) in [("ordinary", body), ("later", "Later reply")] {
        w.apply(
            key,
            "worker-a",
            json!({"operation":"comment","thread":main,"body":text}),
        );
    }
    assert_eq!(opening(), json!([{"thread":main,"body":body}]));
}
