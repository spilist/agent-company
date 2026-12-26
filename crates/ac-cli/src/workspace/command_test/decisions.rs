use super::{question_premise::*, *};

fn decisions(w: &Workspace) -> Value {
    w.show()["decisions"].clone()
}

#[test]
fn level_zero_and_the_inbox_list_the_viewers_open_current_questions_oldest_first_with_their_goal() {
    let w = Workspace::new();
    let main = start(&w);
    let (mission, task) = create_work(&w, &main);
    let other = w.apply("other", "commander", json!({"operation":"discuss","target":{"kind":"main"},"body":"A separate matter","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    let about = w.apply("about", "commander", json!({"operation":"discuss","target":{"kind":"mission","id":mission},"body":"How far does this goal reach?","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    assert_eq!(decisions(&w), json!([]));
    let mut routed = work(&w, &main, &mission);
    routed["session"] = json!("worker-b");
    let routed = w.apply("routed", "worker-a", routed)["result"]["object"].clone();
    let asked = question(&w, routed.as_str().unwrap(), "worker-b");
    w.apply("asked", "worker-a", asked);
    assert_eq!(inbox(&w, "worker-a")["goals"][0]["untouched"], false);
    w.apply("first", "worker-a", question(&w, &task, "commander"));
    w.apply("theirs", "worker-a", question(&w, &other, "worker-b"));
    let second = w.apply("second", "worker-a", question(&w, &main, "commander"))["result"].clone();
    w.apply("on-goal", "worker-a", question(&w, &about, "commander"));
    let listed = json!([
        {"question":"first","thread":task,"goal":mission,"repository":"ac"},
        {"question":"second","thread":main,"goal":null,"repository":null},
        {"question":"on-goal","thread":about,"goal":mission,"repository":"ac"}
    ]);
    assert_eq!(decisions(&w), listed);
    assert_eq!(inbox(&w, "worker-a")["decisions"], json!([]));
    let theirs = json!([
        {"question":"asked","thread":routed,"goal":mission,"repository":"ac"},
        {"question":"theirs","thread":other,"goal":null,"repository":null}
    ]);
    assert_eq!(w.show_as("worker-b")["decisions"], theirs);
    assert_eq!(inbox(&w, "worker-b")["decisions"], theirs);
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

    change_requirements(&w, "changed", &task);
    assert_eq!(standing(&task)["needs_me"], false);
    assert_eq!(decisions(&w), json!([listed[1], listed[2]]));
    let mut again = question(&w, &task, "commander");
    again["supersedes"] = json!("first");
    w.apply("first-again", "worker-a", again);
    assert_eq!(
        decisions(&w),
        json!([listed[1], listed[2], {"question":"first-again","thread":task,"goal":mission,"repository":"ac"}])
    );
    w.apply(
        "answer",
        "commander",
        answer(&main, "second", &second["response_basis"]),
    );
    assert_eq!(decisions(&w).as_array().unwrap().len(), 2);
    assert_eq!(standing(&main)["needs_me"], false);

    cancel(&w, "cancel", &task);
    let view = w.show();
    assert_eq!(
        found(&view, "questions", "id", "first-again")["state"],
        "yours"
    );
    assert_eq!(view["decisions"], json!([listed[2]]));
    assert_eq!(standing(&task)["needs_me"], false);
    assert_ne!(standing(&task)["state"], "your_decision");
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
    let journal = w.hold_revision();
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
        ("gzip, deflate, br, zstd", "gzip", &[0x1f, 0x8b][..]),
        ("gzip;q=0, zstd", "zstd", &[0x28, 0xb5, 0x2f, 0xfd][..]),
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
    journal.execute_batch("ROLLBACK").unwrap();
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
fn an_answer_is_owed_to_the_current_main_and_the_assigned_worker_independently() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    let assign = |key: &str, session: &str| {
        let now = thread(&w, &task);
        w.apply(key, "worker-a", json!({"operation":"assign","thread":task,"generation":now["generation"],"expected":now["basis"]["task"]["expected"],"session":session,"reason":"Fixture route"}));
    };
    let answered = |key: &str, body: &str| {
        let mut ask = question(&w, &task, "commander");
        ask["body"] = json!(body);
        w.apply(key, "worker-a", ask)["result"]["response_basis"].clone()
    };
    let owed = |session: &str| {
        w.show()["delivery"]["pending"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["thread"] == task && p["session"] == session)
            .map_or(0, |p| p["count"].as_u64().unwrap())
    };
    assign("delegate", "worker-b");
    let basis = answered("asks", "Which boundary?");
    w.apply("answer", "commander", answer(&task, "asks", &basis));
    assert_eq!(owed("worker-a"), 1);
    let worker = owed("worker-b");
    assert!(worker > 0);
    let digest = found(&w.show(), "comments", "id", "answer")["source"]["snapshot"].clone();
    w.apply(
        "main-read",
        "worker-a",
        json!({"operation":"acknowledge","thread":task,"comment":"answer","digest":digest}),
    );
    assert_eq!((owed("worker-a"), owed("worker-b")), (0, worker));

    assign("keep-route", "worker-a");
    let basis = answered("before-handoff", "Proceed?");
    w.apply("bind-successor", "worker-b", binding(1, "worker-b"));
    let before = owed("worker-b");
    w.apply(
        "after-handoff",
        "commander",
        answer(&task, "before-handoff", &basis),
    );
    assert_eq!(owed("worker-b"), before + 1);
}

#[test]
fn upgrade_returns_an_ended_worker_with_the_commanders_messages_but_keeps_a_later_assignment() {
    let mut w = Workspace::new();
    let main = start(&w);
    let (mission, ended) = create_work(&w, &main);
    let kept = w.apply("kept-work", "worker-a", work(&w, &main, &mission))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("register", "commander", json!({"operation":"register","session":"worker-c","engine":"codex","provider_session":"fixture-worker-c","label":"worker-c"}));
    let workers = [(&ended, "worker-b"), (&kept, "worker-c")];
    let assign = |key: &str, task: &str, session: &str, generation: &Value| {
        w.apply(key, "worker-a", json!({"operation":"assign","thread":task,"generation":generation,"expected":thread(&w, task)["basis"]["task"]["expected"],"session":session,"reason":"Explicit routing decision"}));
    };
    let observed = thread(&w, &kept)["generation"].clone();
    for (task, session) in workers {
        w.apply(&format!("{session}-grant"), "commander", json!({"operation":"grant","session":session,"scope":{"kind":"target","key":format!("task:{task}")},"capabilities":["work"],"source":source,"reason":"Started as a worker for this task"}));
        assign(&format!("start-{session}"), task, session, &observed);
    }
    for (key, actor) in [("backlog", "commander"), ("own-backlog", "worker-a")] {
        w.apply(
            key,
            actor,
            json!({"operation":"comment","thread":ended,"body":"Please see this when you resume."}),
        );
    }
    for (_, session) in workers {
        w.apply(
            &format!("end-{session}"),
            "commander",
            json!({"operation":"revoke","grant":format!("{session}-grant"),"reason":"The worker session ended"}),
        );
    }
    assign("new-assignment", &kept, "worker-c", &observed);
    let (route, tasks) = (thread(&w, &kept), w.show()["journal"]["tasks"].clone());
    super::super::migration::upgrade_from_15(&mut w);
    assert_eq!(thread(&w, &kept)["session"], "worker-c");
    assert_eq!(thread(&w, &kept)["generation"], route["generation"]);
    assert_eq!(thread(&w, &ended)["session"], "worker-a");
    assert_eq!(thread(&w, &ended)["route_role"], "main");
    assert_eq!(w.show()["journal"]["tasks"], tasks);
    let pending = w.show()["delivery"]["pending"].clone();
    let mut rows = pending.as_array().unwrap().iter();
    let returned = rows.find(|p| p["thread"] == ended && p["session"] == "worker-a");
    assert_eq!(
        returned.unwrap()["count"],
        1,
        "only the commander's missed message returns to main: {pending}"
    );
}
