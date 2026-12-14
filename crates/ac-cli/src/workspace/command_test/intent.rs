use super::*;

fn mission(w: &Workspace, id: &str) -> Value {
    let view = w.show();
    let all = view["journal"]["missions"].as_array().unwrap();
    all.iter().find(|m| m["id"] == id).unwrap().clone()
}

fn amend(thread: &str, comment: &str, body: &str) -> Value {
    json!({"operation":"amend","thread":thread,"comment":comment,"body":body})
}

#[test]
fn an_amended_request_is_citable_and_intent_read_from_an_earlier_text_shows_the_amendment() {
    let w = Workspace::new();
    let main = start(&w);
    let (first, _) = create_work(&w, &main);
    assert_eq!(mission(&w, &first)["revisions"][0]["amended"], Value::Null);
    let corrected = "Own the first-use journey for every case, not only the next one.";
    w.apply("fix", "commander", amend(&main, "intent", corrected));
    let amended = w.show()["comments"][0]["amended"].clone();
    assert_eq!(
        mission(&w, &first)["revisions"][0]["amended"],
        json!({"message":"intent","id":"fix","at":amended["at"],"digest":amended["digest"]}),
        "intent read from the first text says the text was amended since"
    );

    let cite = |event: &str, snapshot: &Value| {
        let mut command = interpret(&w, &main);
        command["source"] = json!({"session":"ac.workspace","event":event,"snapshot":snapshot});
        command
    };
    w.reject(
        "wrong-digest",
        "worker-a",
        cite("fix", &w.show()["comments"][0]["source"]["snapshot"]),
    );
    let second = w.apply("goal-2", "worker-a", cite("fix", &amended["digest"]))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let revision = mission(&w, &second)["revisions"][0].clone();
    assert_eq!(revision["original"]["content"][0]["text"], corrected);
    assert_eq!(revision["original"]["role"], "user");
    assert_eq!(
        revision["original"]["record"]["amends"], "intent",
        "the amendment's record names the message it amends"
    );
    assert_eq!(revision["source"]["event"], "fix");
    assert_eq!(revision["amended"], Value::Null, "it cites the latest text");

    w.apply("fix-2", "commander", amend(&main, "intent", "Every case."));
    assert_eq!(
        mission(&w, &second)["revisions"][0]["amended"]["id"],
        "fix-2"
    );
    assert_eq!(
        mission(&w, &first)["revisions"][0]["amended"]["id"],
        "fix-2"
    );

    w.apply(
        "elsewhere",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"Another conversation","session":null}),
    );
    w.apply(
        "fix-elsewhere",
        "commander",
        amend("ws-elsewhere-thread", "elsewhere", "Another, amended"),
    );
    let other = w.show()["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "elsewhere")
        .unwrap()["amended"]["digest"]
        .clone();
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    w.reject("not-here", "worker-b", cite("fix-elsewhere", &other));

    let note = json!({"operation":"comment","thread":main,"body":"An agent's note"});
    w.apply("note", "worker-b", note);
    w.apply(
        "fix-note",
        "worker-b",
        amend(&main, "note", "An agent's corrected note"),
    );
    let view = w.show();
    let noted = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "note")
        .unwrap();
    w.reject(
        "agent-amendment-as-human",
        "worker-b",
        cite("fix-note", &noted["amended"]["digest"]),
    );
}

#[test]
fn an_answer_is_not_amended_and_the_refusal_names_how_the_question_is_replaced() {
    let w = Workspace::new();
    let main = start(&w);
    let q = w.apply("question", "worker-a", question(&w, &main, "commander"))["result"].clone();
    w.apply("answer","commander",json!({"operation":"answer","thread":main,"question":"question","basis":q["response_basis"],"body":"Installation"}));
    let change = amend(&main, "answer", "Whole first use");
    let refused = w
        .command("change-answer", "commander", change.clone())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&refused.stderr).into_owned();
    assert!(
        said.contains("An answer to a question is not amended") && said.contains("supersedes"),
        "{said}"
    );
    w.reject("change-answer-again", "commander", change);
    let view = w.show();
    let answer = view["comments"].as_array().unwrap().iter();
    let answer = answer.clone().find(|c| c["id"] == "answer").unwrap();
    assert_eq!(answer["body"], "Installation");
    assert_eq!(answer["amended"], Value::Null);
    assert_eq!(view["questions"][0]["state"], "answered");
    w.apply(
        "reword",
        "worker-a",
        amend(
            &main,
            "question",
            "Which boundary does this observation cover?",
        ),
    );
}

#[test]
fn goal_title_preserves_accepted_and_running_work_until_real_revision() {
    let w = Workspace::new();
    w.accepted();
    let main = start(&w);
    let mission = "ws-request-mission";
    let mut next = work(&w, &main, mission);
    next["session"] = json!("worker-a");
    let task = w.apply("next", "worker-a", next)["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let expected = || thread(&w, &task)["basis"]["task"]["expected"].clone();
    w.apply(
        "active",
        "worker-a",
        json!({"operation":"take","task":task,"expected":expected()}),
    );
    let running = expected();
    let before = w.show();
    let place = |previous: Option<&str>| json!({"operation":"place_goal","mission":mission,"area":"board","previous":previous,"reason":"Navigation."});
    let mut edit = place(None);
    edit["display_title"] = json!("Installation");
    w.reject("unversioned", "commander", edit.clone());
    edit["mission_revision"] = json!(1);
    let mut blank = edit.clone();
    blank["display_title"] = json!("   ");
    w.reject("blank", "commander", blank);
    let receipt = w.apply("name", "worker-a", edit.clone());
    let mut moved = place(Some("name"));
    moved["area"] = json!("conversation");
    w.apply("move", "commander", moved);
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let encoded: String = db
        .query_row(
            "SELECT request FROM workspace_requests WHERE key='move'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        encoded,
        r#"{"key":"move","actor":"commander","command":{"operation":"place_goal","mission":"ws-request-mission","area":"conversation","previous":"name","reason":"Navigation."}}"#
    );
    assert_eq!(w.apply("name", "worker-a", edit.clone()), receipt);
    let after = w.show();
    assert_eq!(after["goals"][0]["title"], "Installation");
    assert_eq!(after["goals"][0]["met"], 1);
    assert_eq!(after["goals"][0]["work"], before["goals"][0]["work"]);
    for field in ["tasks", "missions", "entries"] {
        assert_eq!(after["journal"][field], before["journal"][field]);
    }
    assert_eq!(expected(), running);
    let mut clear = place(Some("move"));
    clear["mission_revision"] = json!(1);
    w.apply("clear", "commander", clear);
    w.apply("again", "commander", place(Some("clear")));
    assert_eq!(w.show()["goals"][0]["title"], "Recover browser intent");
    edit["previous"] = json!("again");
    w.apply("rename", "commander", edit.clone());
    let mut change = interpret(&w, &main);
    change["mission"] = json!(mission);
    change["mission_revision"] = json!(1);
    w.apply("change", "worker-a", change);
    assert_eq!(w.show()["goals"][0]["title"], "First use works");
    edit["previous"] = json!("rename");
    w.reject("old-revision", "commander", edit);
}
