use super::*;

fn decisions(w: &Workspace) -> Value {
    w.show()["decisions"].clone()
}

#[test]
fn level_zero_lists_the_viewers_open_current_questions_oldest_first_with_their_goal() {
    let w = Workspace::new();
    let main = start(&w);
    let (mission, task) = create_work(&w, &main);
    let other = w.apply("other", "commander", json!({"operation":"discuss","target":{"kind":"main"},"body":"A separate matter","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    assert_eq!(decisions(&w), json!([]));
    w.apply("first", "worker-a", question(&w, &task, "commander"));
    w.apply("theirs", "worker-a", question(&w, &other, "worker-b"));
    let second = w.apply("second", "worker-a", question(&w, &main, "commander"))["result"].clone();
    let listed = json!([
        {"question":"first","thread":task,"goal":mission,"repository":"ac"},
        {"question":"second","thread":main,"goal":null,"repository":null}
    ]);
    assert_eq!(decisions(&w), listed);
    assert_eq!(inbox(&w, "worker-a")["decisions"], json!([]));
    let standing = |id: &str| thread(&w, id)["status"].clone();
    assert_eq!(standing(&task)["needs_me"], true);
    assert_eq!(standing(&task)["also_needs_me"], false);
    assert_eq!(standing(&other)["needs_me"], false);

    let mut look = frame(&w, &other);
    look["attention"] = json!("commander");
    w.apply("look", "worker-a", look);
    assert_eq!(standing(&other)["also_needs_me"], true);
    assert_eq!(standing(&other)["needs_me"], true);
    assert_eq!(decisions(&w), listed);

    w.apply(
        "opinion",
        "commander",
        json!({"operation":"comment","thread":task,"body":"Here is my opinion."}),
    );
    assert_eq!(w.show()["questions"][0]["state"], "yours");
    assert_eq!(decisions(&w), listed);
    w.apply(
        "require-revise",
        "commander",
        json!({"operation":"revise","task":task,"expected":thread(&w,&task)["basis"]["task"]["expected"],"title":"Repair the observed journey","requirements":"Changed criteria after the question.","consumer":"worker-b","reason":"The requirements changed."}),
    );
    assert_eq!(w.show()["questions"][0]["state"], "stale");
    // The stale todo belongs to main, who re-asks: the commander sees nothing stale.
    assert_ne!(thread(&w, &task)["status"]["state"], "question_stale");
    assert_eq!(thread(&w, &task)["status"]["needs_me"], false);
    let main_stale = show_as(&w, "worker-a")["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == task)
        .unwrap()["status"]
        .clone();
    assert_eq!(main_stale["state"], "question_stale");
    assert_eq!(decisions(&w), json!([listed[1]]));
    let mut again = question(&w, &task, "commander");
    again["supersedes"] = json!("first");
    w.apply("first-again", "worker-a", again);
    assert_eq!(w.show()["questions"][0]["state"], "superseded");
    assert_eq!(
        decisions(&w),
        json!([listed[1], {"question":"first-again","thread":task,"goal":mission,"repository":"ac"}])
    );
    w.apply("answer", "commander", json!({"operation":"answer","thread":main,"question":"second","basis":second["response_basis"],"body":"Installation"}));
    assert_eq!(decisions(&w).as_array().unwrap().len(), 1);
    assert_eq!(standing(&main)["needs_me"], false);
}

fn show_as(w: &Workspace, actor: &str) -> Value {
    super::super::success(
        std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "show"])
            .arg(&w.endpoint)
            .arg(w.credential(actor))
            .output()
            .unwrap(),
    )
}

#[test]
fn inbox_and_show_list_the_same_decisions_and_cancelled_work_asks_nothing() {
    let w = Workspace::new();
    let main = start(&w);
    let (mission, task) = create_work(&w, &main);
    let about = w.apply("about", "commander", json!({"operation":"discuss","target":{"kind":"mission","id":mission},"body":"How far does this goal reach?","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    w.apply("on-goal", "worker-a", question(&w, &about, "commander"));
    w.apply("on-work", "worker-a", question(&w, &task, "commander"));
    w.apply("elsewhere", "worker-a", question(&w, &main, "worker-b"));
    assert_eq!(
        decisions(&w),
        json!([
            {"question":"on-goal","thread":about,"goal":mission,"repository":"ac"},
            {"question":"on-work","thread":task,"goal":mission,"repository":"ac"}
        ])
    );
    let theirs = json!([{"question":"elsewhere","thread":main,"goal":null,"repository":null}]);
    assert_eq!(show_as(&w, "worker-b")["decisions"], theirs);
    assert_eq!(inbox(&w, "worker-b")["decisions"], theirs);

    cancel(&w, "cancel", &task);
    assert_eq!(w.show()["questions"][1]["state"], "yours");
    assert_eq!(decisions(&w).as_array().unwrap().len(), 1);
    assert_eq!(thread(&w, &task)["status"]["needs_me"], false);
    assert_ne!(thread(&w, &task)["status"]["state"], "your_decision");
}

#[test]
fn a_compressed_state_is_smaller_keeps_its_tag_and_still_answers_not_modified() {
    let w = Workspace::new();
    let main = start(&w);
    let (mission, task) = create_work(&w, &main);
    let key = fs::read_to_string(w.credential("commander")).unwrap();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    let state = |encoding: &str, tag: &str, view: &str| {
        let mut response = agent
            .get(format!("{}/api/state", w.endpoint))
            .header("authorization", format!("Bearer {}", key.trim()))
            .header("accept-encoding", encoding)
            .header("ac-view", view)
            .header("if-none-match", tag)
            .call()
            .unwrap();
        let header = |name| {
            response
                .headers()
                .get(name)
                .map(|v| v.to_str().unwrap().to_owned())
        };
        let (tag, encoding) = (header("etag").unwrap(), header("content-encoding"));
        let body = response.body_mut().read_to_vec().unwrap();
        (response.status().as_u16(), tag, encoding, body)
    };
    let (status, tag, encoding, plain) = state("identity", "none", "full");
    assert_eq!((status, encoding), (200, None));
    assert_eq!(
        serde_json::from_slice::<Value>(&plain).unwrap()["schema"],
        "ac.workspace.v3"
    );
    let (status, board_tag, _, board) = state("identity", &tag, "board");
    assert_eq!(status, 200);
    assert_ne!(tag, board_tag);
    let full: Value = serde_json::from_slice(&plain).unwrap();
    let board: Value = serde_json::from_slice(&board).unwrap();
    assert!(!full["journal"]["entries"].as_array().unwrap().is_empty());
    let original = &full["journal"]["missions"][0]["revisions"][0];
    assert!(original["original"].is_object());
    assert_eq!(
        board["journal"]["missions"],
        json!([{"id":mission,"revisions":[{"title":original["title"]}]}])
    );
    assert_eq!(board["journal"]["tasks"][0]["id"], task);
    assert!(board["journal"].get("entries").is_none());
    assert_eq!(board["journal"]["tasks"], full["journal"]["tasks"]);
    assert_eq!(state("identity", &board_tag, "board").0, 304);
    assert_eq!(state("identity", &board_tag, "full").0, 200);
    for (accept, expected, magic) in [
        ("gzip, zstd;q=0", "gzip", &[0x1f, 0x8b][..]),
        (
            "gzip, deflate, br, zstd",
            "zstd",
            &[0x28, 0xb5, 0x2f, 0xfd][..],
        ),
    ] {
        let (status, same, encoding, packed) = state(accept, "none", "full");
        assert_eq!(
            (status, &same, encoding.as_deref()),
            (200, &tag, Some(expected))
        );
        assert!(packed.starts_with(magic));
        assert!(
            packed.len() * 2 < plain.len(),
            "{} of {}",
            packed.len(),
            plain.len()
        );
        let (status, same, _, body) = state(accept, &tag, "full");
        assert_eq!((status, &same, body.len()), (304, &tag, 0));
    }
}

#[test]
fn level_zero_draws_each_conversation_on_exactly_one_whiteboard_and_counts_what_has_no_area() {
    let w = Workspace::new();
    let main = start(&w);
    let (mission, task) = create_work(&w, &main);
    let plain = w.apply("plain", "commander", json!({"operation":"discuss","target":{"kind":"main"},"body":"A separate matter","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    let view = w.show();
    let list = view["boards"]["list"].as_array().unwrap();
    let keys: Vec<_> = list.iter().map(|b| b["key"].as_str().unwrap()).collect();
    assert_eq!(
        keys,
        [
            format!("mission:{mission}").as_str(),
            "area:ac:conversation",
            "area:ac:board",
            "area:ac:company",
            "area:ac:correctness",
            "area:ac:developer",
            "other"
        ]
    );
    let on = |key: &str| list.iter().find(|b| b["key"] == key).unwrap()["threads"].clone();
    assert_eq!(on(&format!("mission:{mission}")), json!([task]));
    assert_eq!(on("other"), json!([main, plain]));
    assert_eq!(on("area:ac:board"), json!([]));
    let placed: usize = list
        .iter()
        .map(|b| b["threads"].as_array().unwrap().len())
        .sum();
    assert_eq!(placed, view["threads"].as_array().unwrap().len());
    assert_eq!(view["boards"]["no_area"], json!({"goals":1,"threads":3}));
    assert_eq!(list[3]["readings"], json!([]));
    w.apply("observe", "worker-a", json!({"operation":"observe","valid_seconds":600,"readings":[{"subject":"deployment","level":"attention","summary":""}]}));
    let list = w.show()["boards"]["list"].clone();
    assert_eq!(list[3]["readings"], json!(["deployment"]));
    assert_eq!(list[1]["readings"], json!([]));
}

#[test]
fn an_answer_to_mains_question_is_owed_to_main_and_the_assigned_worker_independently() {
    let w = Workspace::new();
    let main_thread = start(&w);
    let (_, task) = create_work(&w, &main_thread);
    let before = thread(&w, &task);
    w.apply("delegate", "worker-a", json!({"operation":"assign","thread":task,"generation":before["generation"],"expected":before["basis"]["task"]["expected"],"session":"worker-b","reason":"Delegate the work"}));
    let asked =
        w.apply("main-asks", "worker-a", question(&w, &task, "commander"))["result"].clone();
    w.apply("main-answer", "commander", json!({"operation":"answer","thread":task,"question":"main-asks","basis":asked["response_basis"],"body":"Approved"}));
    let pending = w.show()["delivery"]["pending"].clone();
    let rows = pending.as_array().unwrap();
    assert!(
        rows.iter()
            .any(|p| p["thread"] == task && p["session"] == "worker-a" && p["count"] == 1),
        "main gets the answer: {pending}"
    );
    assert!(
        rows.iter()
            .any(|p| p["thread"] == task && p["session"] == "worker-b"),
        "the worker keeps its independent route: {pending}"
    );
    let digest = w.show()["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "main-answer")
        .unwrap()["source"]["snapshot"]
        .clone();
    w.apply(
        "main-read",
        "worker-a",
        json!({"operation":"acknowledge","thread":task,"comment":"main-answer","digest":digest}),
    );
    let pending = w.show()["delivery"]["pending"].clone();
    assert!(
        !pending
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["thread"] == task && p["session"] == "worker-a")
    );
    assert!(
        pending
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["thread"] == task && p["session"] == "worker-b")
    );
}

#[test]
fn an_answer_follows_main_when_its_asking_session_is_replaced() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    let current = thread(&w, &task);
    w.apply("keep-route", "worker-a", json!({"operation":"assign","thread":task,"generation":current["generation"],"expected":current["basis"]["task"]["expected"],"session":"worker-a","reason":"Keep the conversation assigned"}));
    let asked = w.apply(
        "before-handoff",
        "worker-a",
        question(&w, &task, "commander"),
    )["result"]
        .clone();
    w.apply("bind-successor", "worker-b", binding(1, "worker-b"));
    w.apply("after-handoff", "commander", json!({"operation":"answer","thread":task,"question":"before-handoff","basis":asked["response_basis"],"body":"Proceed"}));
    let pending = w.show()["delivery"]["pending"].clone();
    assert!(
        pending
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["thread"] == task && p["session"] == "worker-b"),
        "successor receives the answer: {pending}"
    );
}

fn work_with_worker_grant(w: &Workspace) -> String {
    let main = start(w);
    let (_, task) = create_work(w, &main);
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("worker-b-grant", "commander", json!({"operation":"grant","session":"worker-b","scope":{"kind":"target","key":format!("task:{task}")},"capabilities":["work"],"source":source,"reason":"Started as a worker for this task"}));
    task
}

#[test]
fn upgrade_returns_an_ended_worker_and_redelivers_commander_but_not_own_messages() {
    let mut w = Workspace::new();
    let task = work_with_worker_grant(&w);
    let current = thread(&w, &task);
    w.apply("assign-worker", "worker-a", json!({"operation":"assign","thread":task,"generation":current["generation"],"expected":current["basis"]["task"]["expected"],"session":"worker-b","reason":"Worker starts"}));
    w.apply(
        "backlog",
        "commander",
        json!({"operation":"comment","thread":task,"body":"Please see this when you resume."}),
    );
    w.apply(
        "own-backlog",
        "worker-a",
        json!({"operation":"comment","thread":task,"body":"Own missed note."}),
    );
    w.apply(
        "worker-ended",
        "commander",
        json!({"operation":"revoke","grant":"worker-b-grant","reason":"The worker session ended"}),
    );
    let previous = w.show()["journal"]["tasks"].clone();
    super::super::migration::upgrade_from_15(&mut w);
    assert_eq!(thread(&w, &task)["session"], "worker-a");
    assert_eq!(thread(&w, &task)["route_role"], "main");
    assert_eq!(w.show()["journal"]["tasks"], previous);
    let pending = w.show()["delivery"]["pending"].clone();
    let entry = pending
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["thread"] == task && p["session"] == "worker-a")
        .cloned();
    assert!(
        entry.is_some(),
        "the missed commander message returns to main: {pending}"
    );
    assert_eq!(
        entry.unwrap()["count"],
        1,
        "own messages are not redelivered on return: {pending}"
    );
}

#[test]
fn upgrade_does_not_reverse_an_assignment_made_after_the_worker_ended() {
    let mut w = Workspace::new();
    let task = work_with_worker_grant(&w);
    let assign = |key: &str| {
        let current = thread(&w, &task);
        w.apply(key, "worker-a", json!({"operation":"assign","thread":task,"generation":current["generation"],"expected":current["basis"]["task"]["expected"],"session":"worker-b","reason":"Explicit routing decision"}));
    };
    assign("old-assignment");
    w.apply(
        "ended",
        "commander",
        json!({"operation":"revoke","grant":"worker-b-grant","reason":"The worker session ended"}),
    );
    assign("new-assignment");
    let before = thread(&w, &task);
    super::super::migration::upgrade_from_15(&mut w);
    assert_eq!(thread(&w, &task)["session"], "worker-b");
    assert_eq!(thread(&w, &task)["generation"], before["generation"]);
}

#[test]
fn an_assignment_observed_before_a_return_still_wins_and_a_stale_return_never_overrides_it() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    let current = thread(&w, &task);
    w.apply(
        "assign-b",
        "worker-a",
        json!({"operation":"assign","thread":task,"generation":current["generation"],"expected":current["basis"]["task"]["expected"],"session":"worker-b","reason":"Worker starts"}),
    );
    // Main reassigns with the generation observed before the return landed.
    let stale_generation = current["generation"].clone();
    let returned = thread(&w, &task);
    w.apply(
        "return-to-main",
        "worker-a",
        json!({"operation":"return_thread","thread":task,"generation":returned["generation"],"session":"worker-b"}),
    );
    assert_eq!(thread(&w, &task)["session"], "worker-a");
    let fresh = thread(&w, &task);
    // The assignment wins even though the return bumped the generation past the observed one.
    w.apply(
        "assign-again",
        "worker-a",
        json!({"operation":"assign","thread":task,"generation":stale_generation,"expected":fresh["basis"]["task"]["expected"],"session":"worker-b","reason":"New worker starts after return"}),
    );
    assert_eq!(thread(&w, &task)["session"], "worker-b");
    assert_eq!(
        thread(&w, &task)["generation"],
        fresh["generation"].as_u64().unwrap() + 1
    );
    // A stale return from the old route is fenced and must be rejected.
    let stale = w
        .command(
            "stale-return",
            "worker-a",
            json!({"operation":"return_thread","thread":task,"generation":stale_generation,"session":"worker-b"}),
        )
        .output()
        .unwrap();
    assert!(!stale.status.success(), "stale return must be fenced");
    assert_eq!(thread(&w, &task)["session"], "worker-b");
}

#[test]
fn stale_a_question_asked_of_another_is_hidden_from_the_commander() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    w.apply("asked", "worker-a", question(&w, &task, "worker-b"));
    w.apply(
        "revise-changed",
        "commander",
        json!({"operation":"revise","task":task,"expected":thread(&w,&task)["basis"]["task"]["expected"],"title":"Repair the observed journey","requirements":"Changed criteria after the question.","consumer":"worker-b","reason":"The requirements changed."}),
    );
    assert_eq!(w.show()["questions"][0]["state"], "stale");
    let standing = |view: &Value| {
        view["threads"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == task)
            .unwrap()["status"]
            .clone()
    };
    let respondent = standing(&show_as(&w, "worker-b"));
    assert_eq!(
        respondent,
        json!({"state":"question_stale","label":"Question must be asked again","needs_me":true,"also_needs_me":true})
    );
    let main_view = standing(&show_as(&w, "worker-a"));
    assert_eq!(main_view["state"], "question_stale");
    assert_eq!(main_view["needs_me"], true);
    let commander = standing(&w.show());
    assert_ne!(commander["state"], "question_stale");
    assert_eq!(commander["needs_me"], false);
    assert_eq!(commander["also_needs_me"], false);
}

#[test]
fn decision_notification_goes_out_once_across_a_requirement_flip() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    let devices = rusqlite::Connection::open(w.store.join("push-devices.sqlite3")).unwrap();
    devices.execute_batch("CREATE TABLE IF NOT EXISTS devices (id TEXT PRIMARY KEY, route TEXT NOT NULL, endpoint TEXT UNIQUE, decisions INTEGER NOT NULL, comments INTEGER NOT NULL); INSERT INTO devices(id,route,endpoint,decisions,comments) VALUES ('test_device_123456','overlord','https://push.example.test/sub',1,1);").unwrap();
    drop(devices);
    w.apply("asked", "worker-a", question(&w, &task, "commander"));
    w.apply(
        "changed",
        "commander",
        json!({"operation":"revise","task":task,"expected":thread(&w,&task)["basis"]["task"]["expected"],"title":"Repair the observed journey","requirements":"Changed criteria after the question.","consumer":"worker-b","reason":"The requirements changed."}),
    );
    w.apply(
        "back",
        "commander",
        json!({"operation":"revise","task":task,"expected":thread(&w,&task)["basis"]["task"]["expected"],"title":"Repair the observed journey","requirements":"Retain the failure control and verify the consumer path.","consumer":"worker-b","reason":"Back to the original."}),
    );
    assert_eq!(w.show()["questions"][0]["state"], "yours");
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let count: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM workspace_push_outbox WHERE kind='decision' AND thread=?1",
            [&task],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(count, 1);
}

#[test]
fn a_first_read_carries_the_decisions_and_boards_as_the_board_has_them_and_only_the_rows_they_name()
{
    let w = Workspace::new();
    let main = start(&w);
    let (mission, task) = create_work(&w, &main);
    let other = w.apply("other", "commander", json!({"operation":"discuss","target":{"kind":"main"},"body":"A separate matter","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    let mut grounded = question(&w, &task, "commander");
    grounded["grounds"] = json!("Installation failed twice.\n\nThe last line of the grounds.");
    w.apply("first", "worker-a", grounded);
    w.apply("theirs", "worker-a", question(&w, &other, "worker-b"));
    w.apply("second", "worker-a", question(&w, &main, "commander"));
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    let state = |actor: &str, view: &str, tag: &str| {
        let key = fs::read_to_string(w.credential(actor)).unwrap();
        let mut response = agent
            .get(format!("{}/api/state", w.endpoint))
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
    let key = fs::read_to_string(w.credential("commander")).unwrap();
    let kept = agent
        .put(format!("{}/api/drafts/0f8fad5b-d9cb-469f-a165-70867728950e", w.endpoint))
        .header("authorization", format!("Bearer {}", key.trim()))
        .send_json(json!({"revision":0,"command":{"operation":"comment","thread":main,"body":"Not sent yet"}}))
        .unwrap();
    assert_eq!(kept.status().as_u16(), 200);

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
    for absent in [
        "comments", "delivery", "schema", "drafts", "links", "promises",
    ] {
        assert!(
            absent == "comments" || first.get(absent).is_none(),
            "{absent}"
        );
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

    let (_, _, theirs) = state("worker-b", "first", "none");
    let theirs: Value = serde_json::from_slice(&theirs).unwrap();
    assert_eq!(
        theirs["decisions"],
        json!([{"question":"theirs","thread":other,"goal":null,"repository":null}])
    );
    assert_eq!(theirs["written"], 0);
    assert_eq!(theirs["questions"].as_array().unwrap().len(), 1);
}
