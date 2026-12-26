use super::*;

#[test]
fn stored_mend_requests_and_issue_questions_from_older_builds_still_read_and_settle() {
    let mut w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    w.apply("open", "worker-a", question(&w, &task, "commander"));
    w.apply("withdrawn", "worker-a", question(&w, &main, "commander"));
    w.apply(
        "withdraw",
        "commander",
        json!({"operation":"withdraw_question","thread":main,"question":"withdrawn","reason":"No longer needed."}),
    );
    w.apply(
        "mend",
        "commander",
        json!({"operation":"comment","thread":task,"body":"Redo this decision: Wording is unclear."}),
    );
    w.stop();
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let edited = db.execute(
        "UPDATE workspace_questions SET document=json_set(document,'$.mending',json('true'),'$.mend_reason','Wording is unclear.')",
        [],
    );
    assert_eq!(edited, Ok(2));
    let command = json!({"operation":"request_mend","thread":task,"question":"open","reason":"Wording is unclear."});
    let result = json!({"id":"open","thread":task,"state":"mending"});
    let edited = db.execute(
        "UPDATE workspace_requests SET request=json_set(request,'$.command',json(?1)),receipt=json_set(receipt,'$.result',json(?2)) WHERE key='mend'",
        [command.to_string(), result.to_string()],
    );
    assert_eq!(edited, Ok(1));
    w.start();

    let find = |view: &Value, id: &str| {
        let mut questions = view["questions"].as_array().unwrap().iter();
        questions.find(|q| q["id"] == id).unwrap().clone()
    };
    let show = w.show();
    for view in [&show, &w.show_in_view("commander", "board")] {
        let open = find(view, "open");
        assert_eq!(open["state"], "yours");
        assert_eq!(open["current"], true);
        assert!(open.get("mending").is_none() && open.get("mend_reason").is_none());
    }
    assert_eq!(find(&w.show_as("worker-a"), "open")["state"], "waiting");
    let withdrawn = find(&show, "withdrawn");
    assert_eq!(withdrawn["state"], "withdrawn");
    assert_eq!(withdrawn["withdrawal"]["reason"], "No longer needed.");
    let mut comments = show["comments"].as_array().unwrap().iter();
    assert!(comments.any(|c| c["body"] == "Redo this decision: Wording is unclear."));
    let decisions = show["decisions"].as_array().unwrap();
    let decisions: Vec<_> = decisions.iter().map(|d| &d["question"]).collect();
    assert_eq!(decisions, ["open"]);
    for (thread, id, state) in [(&task, "open", "yours"), (&main, "withdrawn", "withdrawn")] {
        let context = format!("{}/api/question-context?thread={thread}", w.endpoint);
        let context = w.http.get(context);
        let context = context.header("Authorization", w.authorization("commander"));
        let context: Value = context.call().unwrap().body_mut().read_json().unwrap();
        assert_eq!(
            (&context["id"], &context["state"]),
            (&json!(id), &json!(state))
        );
    }

    let about = json!({"kind":"issue","id":"https://github.com/example/project/issues/42"});
    let mut asked = question(&w, &main, "worker-b");
    asked["about"] = about.clone();
    w.reject("new", "worker-a", asked);
    let q = w.apply("old", "worker-a", question(&w, &main, "worker-b"))["result"].clone();
    db.execute(
        "UPDATE workspace_questions SET document=json_set(document,'$.about',json(?1)) WHERE id='old'",
        [about.to_string()],
    )
    .unwrap();
    assert_eq!(find(&w.show(), "old")["about"], about);
    w.apply("answer", "worker-b", json!({"operation":"answer","thread":main,"question":"old","basis":q["response_basis"],"body":"Installation"}));
    let answered = find(&w.show(), "old");
    assert_eq!(answered["about"], about);
    assert_eq!(answered["state"], "answered");
}
