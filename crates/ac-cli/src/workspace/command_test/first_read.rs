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
        let mut response = crate::fixture::current(|| {
            agent
                .get(format!("{}/api/state{query}", w.endpoint))
                .header("authorization", format!("Bearer {}", key.trim()))
                .header("accept-encoding", "identity")
                .header("ac-view", view)
                .header("if-none-match", tag)
                .call()
                .unwrap()
        });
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
    let journal = w.hold_revision();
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
    assert_eq!(first["home"], board["home"]);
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
    assert_eq!(row("threads", &json!(main))["done"], false);
    assert_eq!(row("threads", &json!(main))["fold_revision"], 1);
    // The board row carries the work made from the conversation; the first view leaves it out.
    assert!(
        !row("threads", &json!(main))["derived"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    for t in first["threads"].as_array().unwrap() {
        let mut board_row = row("threads", &t["id"]);
        board_row.as_object_mut().unwrap().remove("derived");
        assert_eq!(*t, board_row);
    }
    assert_eq!(
        first["goals"][0],
        json!({"mission":mission,"repository":"ac","title":board["goals"][0]["title"],"closed":false,"pulse":board["goals"][0]["pulse"]})
    );
    assert_eq!(first["journal"]["tasks"][0]["id"], task);
    assert_eq!(
        first["journal"]["tasks"][0]["revisions"][0],
        json!({"title":board["journal"]["tasks"][0]["revisions"][0]["title"]})
    );
    // The board's 304 never answers the first read, and the first read's own tag does.
    assert_eq!(state("commander", "first", &board_tag).0, 200);
    assert_eq!(state("commander", "board", &first_tag).0, 200);
    assert_eq!(state("commander", "first", &first_tag).0, 304);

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
    journal.execute_batch("ROLLBACK").unwrap();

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

#[test]
fn a_goal_pulse_names_each_turn_oldest_first_with_its_record_and_the_first_read_carries_only_that()
{
    let w = Workspace::new();
    let main = start(&w);
    let long_title = "A goal title long enough to wrap twice on a phone ".repeat(4);
    let mission = w.apply("goal", "worker-a", interpret(&w, &main))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let make = |key: &str, title: &str| {
        let mut command = work(&w, &main, &mission);
        command["title"] = json!(title);
        // Keep this worker fixed when main-routed conversations move.
        if key == "w-running" {
            command["session"] = json!("worker-a");
        }
        command["consumer"] = if key == "w-reported" {
            json!("worker-b")
        } else {
            json!("worker-a")
        };
        w.apply(key, "worker-a", command)["result"]["object"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let expected = |task: &str| thread(&w, task)["basis"]["task"]["expected"].clone();
    let take = |key: &str, task: &str| {
        w.apply(
            key,
            "worker-a",
            json!({"operation":"take","task":task,"expected":expected(task)}),
        )["result"]["key"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let report = |key: &str, task: &str| {
        let sortie = take(&format!("{key}-take"), task);
        w.apply(key, "worker-a", json!({"operation":"report","task":task,"expected":expected(task),"sortie":sortie,"summary":"A report body the first read never carries.","evidence":[{"reference":"fixture","observation":"An evidence line the first read never carries."}]}))["result"]["key"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let assess = |key: &str, task: &str, report: &str, verdict: &str| {
        w.apply(key, "worker-a", json!({"operation":"assess","task":task,"expected":expected(task),"report":report,"verdict":verdict,"summary":"Judged.","evidence":[{"reference":"fixture","observation":"Counterexample: nothing delivered.\nRuled out by reading the result."}]}));
    };
    let reported = make("w-reported", &long_title);
    report("r-reported", &reported);
    let before = w.show();
    let pending = before["goals"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["mission"] == mission)
        .unwrap();
    assert_eq!(pending["pulse"]["turns"][0]["next"], "hold");
    assert!(pending["pulse"]["turns"][0]["who"].is_null());
    w.apply("grant-reviewer", "commander", json!({"operation":"grant","session":"worker-b","scope":{"kind":"target","key":format!("task:{reported}")},"capabilities":["assess"],"source":before["comments"][0]["source"],"reason":"Personal reviewer of the reported result."}));
    let waiting = make("w-waiting", "Waiting on a condition");
    let sortie = take("t-waiting", &waiting);
    let resume = "The other service publishes a new reading. ".repeat(8);
    w.apply("wait", "worker-a", json!({"operation":"wait","task":waiting,"expected":expected(&waiting),"sortie":sortie,"reason":"Needs a reading.","resume_when":resume,"uncertain":false,"commit":null}));
    let running = make("w-running", "Running");
    take("t-running", &running);
    let rejected = make("w-rejected", "Rejected and back for pickup");
    let rejected_report = report("r-rejected", &rejected);
    assess("a-rejected", &rejected, &rejected_report, "reject");
    let fresh = make("w-fresh", "Never taken");
    let done = make("w-done", "Accepted result");
    let done_report = report("r-done", &done);
    assess("a-done", &done, &done_report, "accept");

    let board = w.show();
    let goal = board["goals"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["mission"] == mission)
        .unwrap()
        .clone();
    let pulse = &goal["pulse"];
    // Accepted of all uncancelled work, and the latest accepted result with its judge.
    assert_eq!(
        (pulse["met"].clone(), pulse["total"].clone()),
        (json!(1), json!(6))
    );
    assert_eq!(pulse["last"]["task"], done);
    assert_eq!(pulse["last"]["by"], "worker-a");
    let task = |id: &str| {
        board["journal"]["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == id)
            .unwrap()
            .clone()
    };
    assert_eq!(
        pulse["last"]["at"],
        task(&done)["assessments"][0]["recorded_at"]
    );
    // Five unfinished tasks, the oldest four shown and the rest counted (Lean `pulseShown`).
    let turns = pulse["turns"].as_array().unwrap();
    assert_eq!(turns.len(), 4);
    assert_eq!(pulse["more"], 1);
    let since: Vec<_> = turns.iter().map(|t| t["since"].as_str().unwrap()).collect();
    assert!(since.windows(2).all(|p| p[0] <= p[1]), "{since:?}");
    let at = |id: &str| turns.iter().find(|t| t["task"] == id).cloned();
    let judged = at(&reported).unwrap();
    assert_eq!(
        (
            judged["turn"].clone(),
            judged["who"].clone(),
            judged["next"].clone()
        ),
        (json!("judge"), json!("worker-b"), json!("assess"))
    );
    assert_eq!(
        judged["since"],
        task(&reported)["reports"][0]["recorded_at"]
    );
    assert_eq!(
        (judged["main"].clone(), judged["former"].clone()),
        (json!(false), json!(false))
    );
    let held = at(&waiting).unwrap();
    assert_eq!(
        (
            held["turn"].clone(),
            held["next"].clone(),
            held["why"].clone()
        ),
        (json!("worker"), json!("resume"), json!(resume))
    );
    assert_eq!(held["who"], thread(&w, &waiting)["session"]);
    let worked = at(&running).unwrap();
    assert_eq!(worked["main"], true);
    assert_eq!(
        (worked["next"].clone(), worked["dated_by"].clone()),
        (json!("work"), json!("sortie"))
    );
    assert_eq!(worked["since"], task(&running)["sorties"][0]["recorded_at"]);
    // Rejected work went back to pickup at its rejection, which is later than its last revision.
    let back = at(&rejected).unwrap();
    assert_eq!(
        (
            back["turn"].clone(),
            back["who"].clone(),
            back["dated_by"].clone()
        ),
        (json!("pickup"), Value::Null, json!("reopened"))
    );
    assert_eq!(
        back["since"],
        task(&rejected)["assessments"][0]["recorded_at"]
    );
    assert!(back["since"].as_str() > task(&rejected)["revisions"][0]["recorded_at"].as_str());
    assert!(
        at(&fresh).is_none(),
        "the newest turn is the one counted beyond the cap"
    );
    // A wait row the pulse draws says so; the full board keeps the condition and the time.
    let wait = board["waiting"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["task"] == waiting)
        .unwrap()
        .clone();
    assert_eq!(
        (
            wait["pulsed"].clone(),
            wait["why"].clone(),
            wait["since"].clone()
        ),
        (json!(true), json!(resume), held["since"].clone())
    );

    // The first read carries the same pulse and nothing of the reports behind it.
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    let key = fs::read_to_string(w.credential("commander")).unwrap();
    let read_first = || {
        crate::fixture::current(|| {
            agent
                .get(format!("{}/api/state", w.endpoint))
                .header("authorization", format!("Bearer {}", key.trim()))
                .header("accept-encoding", "identity")
                .header("ac-view", "first")
                .call()
                .unwrap()
        })
        .body_mut()
        .read_to_string()
        .unwrap()
    };
    let body = read_first();
    let first: Value = serde_json::from_str(&body).unwrap();
    let row = first["goals"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["mission"] == mission)
        .unwrap();
    assert_eq!(row["pulse"], *pulse);
    assert!(row.get("work").is_none());
    for absent in [
        "A report body the first read never carries.",
        "An evidence line the first read never carries.",
    ] {
        assert!(!body.contains(absent), "{absent}");
    }
    // A goal's pulse is bounded by its shown turns and their fields, even with long titles and conditions.
    let bytes = serde_json::to_string(row).unwrap().len();
    assert!(bytes < 4096, "{bytes}");
    // Sessions named by the pulse are carried for their labels.
    let sessions: Vec<_> = first["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].clone())
        .collect();
    assert!(sessions.contains(&json!("worker-a")), "{sessions:?}");

    let check = |a, b| {
        let board = w.show();
        let first: Value = serde_json::from_str(&read_first()).unwrap();
        let turns = |view: &Value| {
            view["goals"]
                .as_array()
                .unwrap()
                .iter()
                .find(|g| g["mission"] == mission)
                .unwrap()["pulse"]["turns"]
                .clone()
        };
        let current = turns(&board);
        assert_eq!(turns(&first), current);
        let flags = |id: &str| {
            let t = current
                .as_array()
                .unwrap()
                .iter()
                .find(|t| t["task"] == id)
                .unwrap();
            (t["main"].as_bool().unwrap(), t["former"].as_bool().unwrap())
        };
        assert_eq!(flags(&running), a);
        assert_eq!(flags(&reported), b);
    };
    let revoke = |id: &str| {
        w.apply(
            &format!("revoke-{id}"),
            "commander",
            json!({"operation":"revoke_commission","commission":id,"reason":"Rotate main"}),
        );
    };
    let current = (true, false);
    let former = (false, true);
    let never = (false, false);
    revoke("commission");
    check(former, never);
    commission_main(&w, "unbound");
    revoke("unbound");
    check(former, never);

    commission_main(&w, "rotation");
    for (generation, session) in ["worker-a", "worker-b"].into_iter().enumerate() {
        let mut bind = binding(generation as u64, session);
        bind["commission"] = json!("rotation");
        w.apply(&format!("rotate-{session}"), session, bind);
    }
    check(former, current);
    revoke("rotation");
    check(former, former);
}

#[test]
fn a_kept_view_is_its_readers_own_and_always_holds_what_that_reader_wrote() {
    let mut w = Workspace::new();
    fs::write(w.directory.path().join("view-wait"), "0").unwrap();
    w.stop();
    w.start();
    let main = start(&w);
    let read = |actor: &str, view: &str| {
        let mut response = w
            .http
            .get(format!("{}/api/state", w.endpoint))
            .header("Authorization", w.authorization(actor))
            .header("AC-View", view)
            .call()
            .unwrap();
        let old = response.headers().contains_key("ac-stale");
        let body: Value = response.body_mut().read_json().unwrap();
        assert_eq!(body["actor"], actor);
        (old, body)
    };
    let holds = |view: &Value, id: &str| {
        let comments = view["comments"].as_array().unwrap();
        comments.iter().any(|comment| comment["id"] == id)
    };
    let say = |key: &str, actor: &str| {
        let body = json!({"operation":"comment","thread":main,"body":key});
        w.apply(key, actor, body);
    };
    for view in ["first", "board"] {
        read("commander", view);
        read("worker-a", view);
    }
    for round in 0..3 {
        let (theirs, own) = (format!("theirs-{round}"), format!("own-{round}"));
        say(&theirs, "worker-a");
        let (old, board) = read("commander", "board");
        // Without a wait the held answer comes back, and says that it is the older one.
        assert!(old || holds(&board, &theirs));
        say(&own, "commander");
        let (old, board) = read("commander", "board");
        assert!(!old && holds(&board, &own) && holds(&board, &theirs));
        // A draft reaches the store by another route than a request.
        let id = format!("0f8fad5b-d9cb-469f-a165-7086772895{round}e");
        let kept = w
            .http
            .put(format!("{}/api/drafts/{id}", w.endpoint))
            .header("Authorization", w.authorization("commander"))
            .send_json(json!({"revision":0,"command":{"operation":"comment","thread":main,"body":"Not sent"}}))
            .unwrap();
        assert_eq!(kept.status().as_u16(), 200);
        let (old, first) = read("commander", "first");
        assert_eq!((old, &first["written"]), (false, &json!(round + 1)));
    }
}
