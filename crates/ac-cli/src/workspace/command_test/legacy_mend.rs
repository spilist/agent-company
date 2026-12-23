use super::*;

#[test]
fn a_stored_question_about_an_issue_still_reads_and_is_answered_while_a_new_one_is_refused() {
    let w = Workspace::new();
    let main = start(&w);
    let about = json!({"kind":"issue","id":"https://github.com/example/project/issues/42"});
    let mut asked = question(&w, &main, "worker-b");
    asked["about"] = about.clone();
    w.reject("new", "worker-a", asked);
    let q = w.apply("old", "worker-a", question(&w, &main, "worker-b"))["result"].clone();
    rusqlite::Connection::open(w.store.join("journal.sqlite3"))
        .unwrap()
        .execute(
            "UPDATE workspace_questions SET document=json_set(document,'$.about',json(?1)) WHERE id='old'",
            [about.to_string()],
        )
        .unwrap();
    assert_eq!(w.show()["questions"][0]["about"], about);
    w.apply("answer", "worker-b", json!({"operation":"answer","thread":main,"question":"old","basis":q["response_basis"],"body":"Installation"}));
    let state = w.show();
    assert_eq!(state["questions"][0]["about"], about);
    assert_eq!(state["questions"][0]["state"], "answered");
}
