use super::*;

fn ask(
    w: &Workspace,
    thread: &str,
    key: &str,
    body: &str,
    respondent: &str,
    alongside: bool,
    supersedes: Option<&str>,
) -> Value {
    let mut command = json!({
        "operation":"question","thread":thread,"basis":basis(w,thread),
        "body":body,"options":["했다","나중에"],"steps":[format!("{body} 단계")],
        "respondent":respondent,"affects":[],"alongside":alongside
    });
    if let Some(target) = supersedes {
        command["supersedes"] = json!(target);
    }
    w.apply(key, "worker-a", command)["result"].clone()
}

fn by_id<'a>(view: &'a Value, id: &str) -> &'a Value {
    view["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|question| question["id"] == id)
        .unwrap_or_else(|| panic!("{id} missing"))
}

fn seed_correction_as_old_store(w: &mut Workspace, id: &str) {
    w.stop();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "UPDATE workspace_questions SET document=json_set(document,'$.alongside',json('false')) WHERE id=?1",
        [id],
    )
    .unwrap();
    drop(db);
    w.start();
}

#[test]
fn mixed_alongside_correction_keeps_the_earlier_commander_question_open() {
    for respondent in ["commander", "automat"] {
        let (w, thread, _mock) = setup("claude");
        ask(
            &w,
            &thread,
            "mixed-a",
            "장치 A에 로그인해 주세요.",
            "commander",
            false,
            None,
        );
        ask(
            &w,
            &thread,
            "mixed-b",
            "장치 B에 로그인해 주세요.",
            "commander",
            true,
            None,
        );
        let corrected = ask(
            &w,
            &thread,
            "mixed-b-fixed",
            "장치 B에 다시 로그인해 주세요.",
            "commander",
            false,
            Some("mixed-b"),
        );
        assert_eq!(corrected["alongside"], true, "{corrected}");
        w.apply(
            "answer-b-fixed",
            "commander",
            json!({
                "operation":"answer","thread":thread,"question":"mixed-b-fixed",
                "basis":corrected["response_basis"],"body":"했다"
            }),
        );
        let later = ask(
            &w,
            &thread,
            "mixed-c",
            "장치 C에 로그인해 주세요.",
            respondent,
            false,
            None,
        );
        assert_eq!(later["alongside"], true, "joined alongside: {later}");
        assert!(later["supersedes"].is_null(), "{later}");
        let view = w.show();
        let a = by_id(&view, "mixed-a");
        assert_eq!(a["state"], "yours", "{a}");
        assert_eq!(a["current"], true, "{a}");
        assert!(a["superseded_by"].is_null(), "{a}");
        assert!(
            view["decisions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|decision| decision["question"] == "mixed-a"),
            "{view}"
        );
        assert_eq!(by_id(&view, "mixed-b")["state"], "superseded");
    }
}

#[test]
fn old_store_correction_does_not_let_a_later_question_close_the_first_decision() {
    for respondent in ["commander", "automat"] {
        let (mut w, thread, _mock) = setup("claude");
        ask(
            &w,
            &thread,
            "mixed-a",
            "장치 A에 로그인해 주세요.",
            "commander",
            false,
            None,
        );
        ask(
            &w,
            &thread,
            "mixed-b",
            "장치 B에 로그인해 주세요.",
            "commander",
            true,
            None,
        );
        let corrected = ask(
            &w,
            &thread,
            "mixed-b-fixed",
            "장치 B에 다시 로그인해 주세요.",
            "commander",
            false,
            Some("mixed-b"),
        );
        seed_correction_as_old_store(&mut w, "mixed-b-fixed");
        let view = w.show();
        let basis = by_id(&view, "mixed-b-fixed")["response_basis"].clone();
        w.apply(
            "answer-b-fixed",
            "commander",
            json!({
                "operation":"answer","thread":thread,"question":"mixed-b-fixed",
                "basis":basis,"body":"했다"
            }),
        );
        let later = ask(
            &w,
            &thread,
            "mixed-c",
            "장치 C에 로그인해 주세요.",
            respondent,
            false,
            None,
        );
        assert_ne!(later["alongside"], true, "{later}");
        assert!(later["supersedes"].is_null(), "{later}");
        let view = w.show();
        let a = by_id(&view, "mixed-a");
        assert_eq!(a["state"], "yours", "{a}");
        assert_eq!(a["current"], true, "{a}");
        assert!(a["superseded_by"].is_null(), "{a}");
        assert!(
            view["decisions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|decision| decision["question"] == "mixed-a"),
            "corrected={corrected} {view}"
        );
    }
}

#[test]
fn correcting_a_non_latest_alongside_question_inherits_its_flag() {
    let (w, thread, _mock) = setup("claude");
    ask(
        &w,
        &thread,
        "mixed-a",
        "장치 A에 로그인해 주세요.",
        "commander",
        false,
        None,
    );
    ask(
        &w,
        &thread,
        "mixed-b",
        "장치 B에 로그인해 주세요.",
        "commander",
        true,
        None,
    );
    let joined = ask(
        &w,
        &thread,
        "mixed-c",
        "장치 C에 로그인해 주세요.",
        "commander",
        false,
        None,
    );
    assert_eq!(joined["alongside"], true, "latest alongside propagates");
    let corrected = ask(
        &w,
        &thread,
        "mixed-b-fixed",
        "장치 B에 다시 로그인해 주세요.",
        "commander",
        false,
        Some("mixed-b"),
    );
    assert_eq!(corrected["alongside"], true, "{corrected}");
    assert_eq!(corrected["supersedes"], "mixed-b");
    let view = w.show();
    assert_eq!(by_id(&view, "mixed-b")["state"], "superseded");
    assert_eq!(by_id(&view, "mixed-b-fixed")["state"], "yours");
    assert_eq!(by_id(&view, "mixed-a")["state"], "yours");
    assert!(by_id(&view, "mixed-a")["superseded_by"].is_null());
    assert_eq!(by_id(&view, "mixed-c")["state"], "yours");
}

#[test]
fn legacy_adjacent_worker_question_cannot_close_a_commander_question() {
    let (mut w, thread, _mock) = setup("claude");
    ask(
        &w,
        &thread,
        "legacy-a",
        "장치 A에 로그인해 주세요.",
        "commander",
        false,
        None,
    );
    ask(
        &w,
        &thread,
        "legacy-b",
        "작업자 질문인가요?",
        "commander",
        false,
        None,
    );
    w.stop();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "UPDATE workspace_questions SET supersedes=NULL, document=json_set(document,'$.supersedes',json('null'),'$.respondent','automat') WHERE id='legacy-b'",
        [],
    )
    .unwrap();
    drop(db);
    w.start();
    let view = w.show();
    let a = by_id(&view, "legacy-a");
    assert_eq!(a["state"], "yours", "{a}");
    assert_eq!(a["current"], true, "{a}");
    assert!(a["superseded_by"].is_null(), "{a}");
    assert_eq!(by_id(&view, "legacy-b")["supersedes"], Value::Null);
}
