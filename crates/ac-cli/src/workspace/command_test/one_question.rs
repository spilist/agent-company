use super::{question_premise::answer, *};

#[path = "held_question.rs"]
mod held_question;
#[path = "legacy_mend.rs"]
mod legacy_mend;

fn say(w: &Workspace, id: &str, actor: &str, thread: &str, body: &str) {
    let comment = json!({"operation":"comment","thread":thread,"body":body});
    w.apply(id, actor, comment);
}
fn edit(w: &Workspace, id: &str, thread: &str, comment: &str, body: &str) -> Value {
    let amend = json!({"operation":"amend","thread":thread,"comment":comment,"body":body});
    w.apply(id, "commander", amend)
}
fn note(w: &Workspace, id: &str, thread: &str, body: &str) {
    let comment = json!({"operation":"comment","thread":thread,"body":body,"opinion_only":true});
    w.apply(id, "commander", comment);
}

fn withdraw(thread: &str, question: &str, reason: &str) -> Value {
    json!({"operation":"withdraw_question","thread":thread,"question":question,"reason":reason})
}

#[test]
fn main_can_review_acknowledged_comments_on_delegated_work_and_withdraw_by_id() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    let before = thread(&w, &task);
    w.apply("delegate","worker-a",json!({"operation":"assign","thread":task,"generation":before["generation"],"expected":before["basis"]["task"]["expected"],"session":"worker-b","reason":"Delegate"}));
    say(&w, "early", "commander", &task, "Before");
    let asked = w.apply("choose", "worker-a", question(&w, &task, "commander"))["result"].clone();
    say(&w, "elsewhere", "commander", &main, "Wrong thread");
    say(&w, "other", "worker-b", &task, "Worker opinion");
    note(&w, "aside", &task, "A note, not an answer");
    for (id, body) in [("both", "Both"), ("automatic", "Both automatically")] {
        say(&w, id, "commander", &task, body);
        let digest =
            w.show()["comments"].as_array().unwrap().last().unwrap()["source"]["snapshot"].clone();
        w.apply(
            &format!("ack-{id}"),
            "worker-a",
            json!({"operation":"acknowledge","thread":task,"comment":id,"digest":digest}),
        );
    }
    let offers = || inbox(&w, "worker-a")["main_brief"]["possible_answers"].clone();
    assert_eq!(
        offers(),
        json!([
            {"thread":task,"question":"choose","comment":"both","body":"Both"},
            {"thread":task,"question":"choose","comment":"automatic","body":"Both automatically"}
        ])
    );
    let look = std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "look", &w.endpoint])
        .arg(w.credential("worker-a"))
        .output()
        .unwrap();
    assert!(
        String::from_utf8(look.stdout)
            .unwrap()
            .contains("possible answers 2")
    );
    assert_eq!(
        inbox(&w, "worker-b")["main_brief"]["possible_answers"],
        json!([])
    );
    assert_eq!(w.show()["questions"][0]["state"], "yours");
    let close = withdraw(&task, "choose", "Both, as clarified in the conversation");
    w.reject("no-grant", "worker-b", close.clone());
    w.reject("blank", "worker-a", withdraw(&task, "choose", "  "));
    w.reject(
        "wrong",
        "worker-a",
        withdraw(&main, "choose", "Different conversation"),
    );
    let receipt = w.apply("withdraw", "worker-a", close.clone());
    assert_eq!(receipt, w.apply("withdraw", "worker-a", close.clone()));
    w.reject("again", "worker-a", close);
    w.reject(
        "late",
        "commander",
        answer(&task, "choose", &asked["response_basis"]),
    );
    let show = w.show();
    assert_eq!(
        show["questions"][0]["withdrawal"],
        receipt["result"]["withdrawal"]
    );
    assert_eq!(show["questions"][0]["current"], false);
    assert_eq!(show["goals"][0]["work"][0]["undecided"], false);
    assert_eq!(show["decisions"], json!([]));
    assert_eq!(offers(), json!([]));
    let key = std::fs::read_to_string(w.credential("worker-a")).unwrap();
    let context = ureq::get(format!("{}/api/question-context?thread={task}", w.endpoint))
        .header("authorization", format!("Bearer {}", key.trim()))
        .call();
    let context: Value = context.unwrap().body_mut().read_json().unwrap();
    assert_eq!(context["id"], "choose");
    assert_eq!(context["state"], "withdrawn");
    w.apply("later", "worker-a", question(&w, &task, "commander"));
    assert_eq!(w.show()["questions"][0]["state"], "withdrawn");
    assert_eq!(w.show()["questions"][1]["supersedes"], Value::Null);
    assert_eq!(offers(), json!([]));
}

#[test]
fn reviewed_later_comments_keep_their_order() {
    let w = Workspace::new();
    let main = start(&w);
    w.apply("ask", "worker-a", question(&w, &main, "commander"));
    for (id, body) in [("a", "Installation"), ("b", "Any news?"), ("c", "Done?")] {
        say(&w, id, "commander", &main, body);
    }
    let mut cmd = recognize(&w, &main, "ask", "a", "Installation");
    cmd["rationale"] = json!("Follow-up.");
    cmd["reviewed"] = json!(["c", "b"]);
    w.reject("unordered", "worker-a", cmd.clone());
    cmd["reviewed"] = json!(["b", "c"]);
    w.apply("ordered", "worker-a", cmd);
    assert_eq!(w.show()["questions"][0]["state"], "answered");
}

fn recognize(w: &Workspace, task: &str, question: &str, comment: &str, choice: &str) -> Value {
    let view = w.show();
    let c = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == comment)
        .unwrap();
    json!({"operation":"recognize_answer","thread":task,"question":question,
           "basis":thread(w,task)["basis"],"comment":comment,"digest":c["source"]["snapshot"],"choice":choice})
}

pub(super) fn reported_install() -> (Workspace, String) {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    let expected = || thread(&w, &task)["basis"]["task"]["expected"].clone();
    w.apply(
        "take-install",
        "worker-a",
        json!({"operation":"take","task":task,"expected":expected()}),
    );
    w.apply("report-install","worker-a",json!({"operation":"report","task":task,"expected":expected(),"sortie":"ws-take-install","summary":"Delivered.","evidence":[{"reference":"test","observation":"Observed."}],"commit":"0123456789abcdef0123456789abcdef01234567"}));
    (w, task)
}

#[test]
fn install_comment_closes_only_the_offered_head_on_the_current_report() {
    let (w, task) = reported_install();
    let choice = "Install 1111111111111111111111111111111111111111";
    let ask = |id: &str, options: Value, supersedes: Option<&str>| {
        let mut q = question(&w, &task, "commander");
        q["supersedes"] = json!(supersedes);
        q["options"] = options;
        q["body"] = json!("Install this change?");
        w.apply(id, "worker-a", q);
    };
    let post = |id: &str, actor: &str, body: &str| say(&w, id, actor, &task, body);
    ask(
        "ambiguous",
        json!([
            choice,
            "Install 2222222222222222222222222222222222222222",
            "Hold"
        ]),
        None,
    );
    post("early", "commander", "설치 승인");
    let mut ambiguous = recognize(&w, &task, "ambiguous", "early", choice);
    ambiguous["rationale"] = json!("This reason cannot disambiguate multiple versions.");
    w.reject("multiple", "worker-a", ambiguous);
    ask("install", json!([choice, "Hold"]), Some("ambiguous"));
    let record = |id: &str| {
        let mut cmd = recognize(&w, &task, "install", id, choice);
        cmd["rationale"] = json!("The commander confirmed this report's only offered build.");
        cmd
    };
    w.reject("before", "worker-a", record("early"));
    post("yes", "commander", "이 버전으로 올리고 마무리해 주세요");
    let mut blank = record("yes");
    blank["rationale"] = json!("  ");
    w.reject("blank-rationale", "worker-a", blank);
    let mut unexplained = record("yes");
    unexplained.as_object_mut().unwrap().remove("rationale");
    w.reject("unexplained", "worker-a", unexplained);
    let stale = record("yes");
    post("reply", "worker-a", "I read your approval.");
    w.reject("stale", "worker-a", stale);
    w.reject("invented", "worker-a", record("reply"));
    let cmd = record("yes");
    w.reject("other", "worker-b", cmd.clone());
    w.reject("human", "commander", cmd.clone());
    let mut bad = cmd.clone();
    bad["digest"] = json!("different");
    w.reject("digest", "worker-a", bad);
    let before = w.show();
    let receipt = w.apply("recognize", "worker-a", cmd.clone());
    assert_eq!(receipt, w.apply("recognize", "worker-a", cmd.clone()));
    w.reject("duplicate", "worker-a", cmd);
    let after = w.show();
    assert_eq!(before["comments"], after["comments"]);
    assert_eq!(after["decisions"], json!([]));
    let q = &after["questions"][1];
    assert_eq!(q["answer"], "yes");
    assert_eq!(q["state"], "answered");
    assert_eq!(q["recognition"]["choice"], choice);
    assert_eq!(q["recognition"]["actor"], "worker-a");
    assert_eq!(
        q["recognition"]["digest"],
        receipt["result"]["recognition"]["digest"]
    );
    for (id, actor) in [("install", "worker-a"), ("yes", "commander")] {
        w.reject(
            &format!("change-{id}"),
            actor,
            json!({"operation":"amend","thread":task,"comment":id,"body":"Hold"}),
        );
    }
}

#[test]
fn only_the_latest_unedited_commander_text_is_recognized() {
    let w = Workspace::new();
    let main = start(&w);
    w.apply("ask", "worker-a", question(&w, &main, "commander"));
    assert_eq!(
        w.apply("repeat", "worker-a", question(&w, &main, "commander"))["result"]["id"],
        "ask"
    );
    let post = |id: &str, body: &str| say(&w, id, "commander", &main, body);
    let refuse = |key: &str, id: &str| {
        w.reject(
            key,
            "worker-a",
            recognize(&w, &main, "ask", id, "Installation"),
        );
    };
    post("first", "Installation");
    post("stop", "Please wait");
    refuse("older", "first");
    post("second", "Installation");
    edit(&w, "edit", &main, "second", "Changed my mind");
    refuse("edited", "second");
    note(&w, "opinion", &main, "Installation");
    refuse("opinion-only", "opinion");
    post("third", "Installation");
    note(&w, "note-after-choice", &main, "Whole first use");
    let literal = recognize(&w, &main, "ask", "third", "Installation");
    w.apply("literal", "worker-a", literal);
    assert_eq!(w.show()["questions"][0]["answer"], "third");

    let mut open = question(&w, &main, "commander");
    open["options"] = json!([]);
    w.apply("open", "worker-a", open);
    let words = "Include setup.\nThen verify the first save.";
    post("words", words);
    let whole = recognize(&w, &main, "open", "words", words);
    w.apply("verbatim", "worker-a", whole);
    let q = &w.show()["questions"][1];
    assert_eq!(q["answer"], "words");
    assert_eq!(q["recognition"]["choice"], words);
    assert!(q["recognition"].get("rationale").is_none());

    let head = "Install 1111111111111111111111111111111111111111";
    let mut install = question(&w, &main, "commander");
    install["options"] = json!([head, "Install locally", "Use hosted"]);
    w.apply("install", "worker-a", install);
    post("unreported", head);
    let unreported = recognize(&w, &main, "install", "unreported", head);
    w.reject("no-report", "worker-a", unreported);
    post("local", "Install locally");
    let local = recognize(&w, &main, "install", "local", "Install locally");
    w.apply("select", "worker-a", local);
    assert_eq!(w.show()["questions"][2]["answer"], "local");
}

#[test]
fn questions_stored_by_older_versions_keep_their_state_and_evidence() {
    let mut w = Workspace::new();
    let main = start(&w);
    let ask = |id: &str, body: &str, supersedes: Option<&str>| {
        let mut q = question(&w, &main, "commander");
        q["supersedes"] = json!(supersedes);
        q["body"] = json!(body);
        w.apply(id, "worker-a", q)["result"].clone()
    };
    let first = ask("replaced", "Keep the goals?", None);
    let key = std::fs::read_to_string(w.credential("commander")).unwrap();
    let context = ureq::get(format!("{}/api/question-context?thread={main}", w.endpoint))
        .header("authorization", format!("Bearer {}", key.trim()))
        .call();
    let context: Value = context.unwrap().body_mut().read_json().unwrap();
    assert_eq!(context["state"], "yours", "{context}");
    ask("reviewed", "Keep the schedule?", Some("replaced"));
    say(&w, "approved", "commander", &main, "Installation");
    say(&w, "later", "commander", &main, "Any news?");
    let mut cmd = recognize(&w, &main, "reviewed", "approved", "Installation");
    cmd["reviewed"] = json!(["later"]);
    w.reject("literal-followup-needs-reason", "worker-a", cmd.clone());
    cmd["rationale"] = json!("The later message asks for progress.");
    w.apply("record", "worker-a", cmd);
    w.stop();
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute_batch(
        r#"UPDATE workspace_questions SET document=json_set(document,'$.mending',json('true'),'$.mend_reason','Wording is unclear.');
        UPDATE workspace_questions SET supersedes=NULL,document=json_set(json_remove(document,'$.recognition.reviewed'),'$.supersedes',NULL,'$.recognition.status_comment','later') WHERE id='reviewed';"#,
    )
    .unwrap();
    drop(db);
    w.start();
    let view = w.show();
    let q = |id: &str| found(&view, "questions", "id", id);
    assert_eq!(q("replaced")["state"], "superseded");
    assert_eq!(q("reviewed")["recognition"]["reviewed"], json!(["later"]));
    assert_eq!(view["decisions"], json!([]));
    assert_eq!(
        inbox(&w, "worker-a")["main_brief"]["possible_answers"],
        json!([])
    );
    w.reject(
        "revived",
        "commander",
        answer(&main, "replaced", &first["response_basis"]),
    );
    w.reject(
        "rewrite",
        "commander",
        json!({"operation":"amend","thread":main,"comment":"later","body":"Changed my mind"}),
    );
}
