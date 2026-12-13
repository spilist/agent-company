use super::*;

fn withdraw(thread: &str, question: &str, reason: &str) -> Value {
    json!({"operation":"withdraw_question","thread":thread,"question":question,"reason":reason})
}

#[test]
fn answering_the_replacement_never_revives_an_earlier_decision() {
    let mut w = Workspace::new();
    let main = start(&w);
    let first = w.apply("goals", "worker-a", question(&w, &main, "commander"))["result"].clone();
    let repeated = w.apply("repeat", "worker-a", question(&w, &main, "commander"));
    assert_eq!(repeated["result"]["id"], "goals");
    w.apply(
        "opinion",
        "commander",
        json!({"operation":"comment","thread":main,"body":"Keep the time."}),
    );
    let mut new = question(&w, &main, "commander");
    new["body"] = json!("Keep the schedule?");
    let next = w.apply("schedule", "worker-a", new)["result"].clone();
    assert_eq!(next["supersedes"], "goals");
    let show = w.show();
    assert_eq!(show["decisions"].as_array().unwrap().len(), 1);
    assert_eq!(show["decisions"][0]["question"], "schedule");
    assert_eq!(show["questions"][0]["superseded_by"], "schedule");
    assert_eq!(
        inbox(&w, "worker-a")["main_brief"]["possible_answers"],
        json!([])
    );
    let late = json!({"operation":"answer","thread":main,"question":"goals","basis":first["response_basis"],"body":"Yes"});
    w.reject("late", "commander", late.clone());
    w.reject(
        "old",
        "worker-a",
        withdraw(&main, "goals", "Already settled"),
    );
    w.apply("confirm","commander",json!({"operation":"answer","thread":main,"question":"schedule","basis":next["response_basis"],"body":"Keep it"}));
    assert_eq!(w.show()["decisions"], json!([]));
    w.reject(
        "closed",
        "worker-a",
        withdraw(&main, "schedule", "Already settled"),
    );
    w.stop();
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute("UPDATE workspace_questions SET supersedes=NULL,document=json_set(document,'$.supersedes',NULL) WHERE id='schedule'",[]).unwrap();
    drop(db);
    w.start();
    w.apply(
        "after",
        "commander",
        json!({"operation":"comment","thread":main,"body":"Already decided."}),
    );
    assert_eq!(w.show()["decisions"], json!([]));
    assert_eq!(w.show()["questions"][0]["state"], "superseded");
    assert_eq!(
        inbox(&w, "worker-a")["main_brief"]["possible_answers"],
        json!([])
    );
    w.reject("legacy-late", "commander", late);
    w.apply("new-ask", "worker-a", question(&w, &main, "commander"));
    let mut wrong = question(&w, &main, "commander");
    wrong["supersedes"] = json!("schedule");
    w.reject("wrong-target", "worker-a", wrong);
}

#[test]
fn main_can_review_acknowledged_comments_on_delegated_work_and_withdraw_by_id() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    let before = thread(&w, &task);
    w.apply("delegate","worker-a",json!({"operation":"assign","thread":task,"generation":before["generation"],"expected":before["basis"]["task"]["expected"],"session":"worker-b","reason":"Delegate"}));
    let comment =
        |thread: &str, body: &str| json!({"operation":"comment","thread":thread,"body":body});
    w.apply("early", "commander", comment(&task, "Before"));
    let asked = w.apply("choose", "worker-a", question(&w, &task, "commander"))["result"].clone();
    w.apply("elsewhere", "commander", comment(&main, "Wrong thread"));
    w.apply("other", "worker-b", comment(&task, "Worker opinion"));
    for (id, body) in [("both", "Both"), ("automatic", "Both automatically")] {
        w.apply(id, "commander", comment(&task, body));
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
    w.reject("late","commander",json!({"operation":"answer","thread":task,"question":"choose","basis":asked["response_basis"],"body":"Yes"}));
    w.reject(
        "redo",
        "commander",
        json!({"operation":"request_mend","thread":task,"question":"choose","reason":"Redo"}),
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
    w.apply("later", "worker-a", question(&w, &task, "commander"));
    assert_eq!(w.show()["questions"][0]["state"], "withdrawn");
    assert_eq!(w.show()["questions"][1]["supersedes"], Value::Null);
    assert_eq!(offers(), json!([]));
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

fn reported_install() -> (Workspace, String) {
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
    let ask = |id: &str, options: Value| {
        let mut q = question(&w, &task, "commander");
        q["options"] = options;
        q["body"] = json!("Install this change?");
        w.apply(id, "worker-a", q);
    };
    let post = |id: &str, actor: &str, body: &str| {
        w.apply(
            id,
            actor,
            json!({"operation":"comment","thread":task,"body":body}),
        );
    };
    ask(
        "ambiguous",
        json!([
            choice,
            "Install 2222222222222222222222222222222222222222",
            "Hold"
        ]),
    );
    post("early", "commander", "설치 승인");
    w.reject(
        "multiple",
        "worker-a",
        recognize(&w, &task, "ambiguous", "early", choice),
    );
    ask("install", json!([choice, "Hold"]));
    let record = |id: &str| recognize(&w, &task, "install", id, choice);
    w.reject("before", "worker-a", record("early"));
    post("unclear", "commander", "설치 승인 조건이 뭐지?");
    w.reject("unclear-answer", "worker-a", record("unclear"));
    for (key, option) in [("reason-install", choice), ("reason-hold", "Hold")] {
        let mut invented = recognize(&w, &task, "install", "unclear", option);
        invented["rationale"] = json!("I believe this is the intended choice.");
        w.reject(key, "worker-a", invented);
    }
    post("yes", "commander", "설치 승인");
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
    w.reject(
        "wrong",
        "worker-a",
        recognize(&w, &task, "install", "yes", "Hold"),
    );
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
fn latest_unedited_commander_choice_only() {
    let w = Workspace::new();
    let main = start(&w);
    w.apply("ask", "worker-a", question(&w, &main, "commander"));
    let record = |id: &str| recognize(&w, &main, "ask", id, "Installation");
    let post = |id: &str, body: &str| {
        w.apply(
            id,
            "commander",
            json!({"operation":"comment","thread":main,"body":body}),
        );
    };
    post("first", "Installation");
    post("stop", "Please wait");
    w.reject("older", "worker-a", record("first"));
    post("second", "Installation");
    w.apply(
        "edit",
        "commander",
        json!({"operation":"amend","thread":main,"comment":"second","body":"Changed my mind"}),
    );
    w.reject("edited", "worker-a", record("second"));
    w.apply(
        "opinion",
        "commander",
        json!({"operation":"comment","thread":main,"body":"Installation","opinion_only":true}),
    );
    w.reject("opinion-only", "worker-a", record("opinion"));
    post("third", "Installation");
    w.apply("literal", "worker-a", record("third"));
    assert_eq!(w.show()["questions"][0]["answer"], "third");
}

#[test]
fn main_explains_a_paraphrase_but_cannot_reverse_an_explicit_option() {
    let w = Workspace::new();
    let main = start(&w);
    w.apply("ask", "worker-a", question(&w, &main, "commander"));
    w.apply(
        "explicit",
        "commander",
        json!({"operation":"comment","thread":main,"body":"Whole first use"}),
    );
    let mut reversed = recognize(&w, &main, "ask", "explicit", "Installation");
    reversed["rationale"] = json!("I want a narrower scope.");
    w.reject("override", "worker-a", reversed);

    let words = "설치부터 첫 사용이 끝날 때까지 전부 봐줘";
    w.apply(
        "paraphrase",
        "commander",
        json!({"operation":"comment","thread":main,"body":words}),
    );
    let mut cmd = recognize(&w, &main, "ask", "paraphrase", "Whole first use");
    w.reject("no-explanation", "worker-a", cmd.clone());
    cmd["rationale"] = json!("  ");
    w.reject("empty-explanation", "worker-a", cmd.clone());
    cmd["rationale"] = json!("The comment asks for every step through the end of first use.");
    let mut invented = cmd.clone();
    invented["choice"] = json!("Maintenance");
    w.reject("other-choice", "worker-a", invented);
    w.reject("wrong-session", "worker-b", cmd.clone());
    assert_eq!(w.show()["questions"][0]["answer"], Value::Null);
    let receipt = w.apply("judged", "worker-a", cmd.clone());
    assert_eq!(w.apply("judged", "worker-a", cmd.clone()), receipt);
    let v = w.show();
    assert_eq!(
        v["questions"][0]["recognition"]["rationale"],
        cmd["rationale"]
    );
    assert_eq!(v["questions"][0]["recognition"]["choice"], cmd["choice"]);
    assert_eq!(v["questions"][0]["answer"], "paraphrase");
    assert_eq!(v["wiki"]["decisions_made"][0]["answer_body"], words);
}

#[test]
fn an_open_question_records_the_entire_original_comment() {
    let w = Workspace::new();
    let main = start(&w);
    let mut q = question(&w, &main, "commander");
    q["options"] = json!([]);
    w.apply("ask", "worker-a", q);
    let words = "Include setup.\nThen verify the first save.";
    w.apply(
        "words",
        "commander",
        json!({"operation":"comment","thread":main,"body":words}),
    );
    let mut partial = recognize(&w, &main, "ask", "words", "Include setup.");
    partial["rationale"] = json!("Only the first step matters.");
    w.reject("partial", "worker-a", partial);
    w.apply(
        "verbatim",
        "worker-a",
        recognize(&w, &main, "ask", "words", words),
    );
    let q = &w.show()["questions"][0];
    assert_eq!(q["answer"], "words");
    assert_eq!(q["recognition"]["choice"], words);
    assert!(q["recognition"].get("rationale").is_none());
}

#[test]
fn status_question_preserves_explicit_approval_only_after_review() {
    for status in [
        "이 결정이 왜 안 사라지지?",
        "Why is this decision still pending?",
    ] {
        let (w, task) = reported_install();
        let choice = "Install 1111111111111111111111111111111111111111";
        let mut q = question(&w, &task, "commander");
        q["options"] = json!([choice, "Hold"]);
        w.apply("ask", "worker-a", q);
        let post = |id: &str, body: &str| {
            w.apply(
                id,
                "commander",
                json!({"operation":"comment","thread":task,"body":body}),
            );
        };
        let reviewed = |id: &str, later: &str| {
            let mut cmd = recognize(&w, &task, "ask", id, choice);
            cmd["status_comment"] = json!(later);
            cmd["rationale"] = json!("The later question asks about the open indicator only.");
            cmd
        };
        post("unclear", "Is approval required?");
        post("inquiry", status);
        w.reject("invent", "worker-a", reviewed("unclear", "inquiry"));
        post("before", "설치 승인");
        post("wait", "Hold");
        post("second", status);
        w.reject("skip-withdrawal", "worker-a", reviewed("before", "second"));
        post("conditional", "설치 승인");
        post("conditions", &format!("{status} Wait until Friday."));
        w.reject(
            "trailing",
            "worker-a",
            reviewed("conditional", "conditions"),
        );
        post("edit-source", "설치 승인");
        post("withdrawal", "Hold");
        w.apply(
            "change-to-status",
            "commander",
            json!({"operation":"amend","thread":task,"comment":"withdrawal","body":status}),
        );
        w.reject(
            "edited-status",
            "worker-a",
            reviewed("edit-source", "withdrawal"),
        );
        post("approved", "설치 승인");
        post("later", status);
        let cmd = reviewed("approved", "later");
        w.reject(
            "no-review",
            "worker-a",
            recognize(&w, &task, "ask", "approved", choice),
        );
        let mut blank = cmd.clone();
        blank["rationale"] = json!("");
        w.reject("blank", "worker-a", blank);
        w.apply(
            "reply",
            "worker-a",
            json!({"operation":"comment","thread":task,"body":"Checking."}),
        );
        w.reject("stale", "worker-a", cmd);
        let cmd = reviewed("approved", "later");
        let receipt = w.apply("record", "worker-a", cmd.clone());
        assert_eq!(receipt, w.apply("record", "worker-a", cmd));
        let view = w.show();
        let q = &view["questions"][0];
        assert_eq!(q["answer"], "approved");
        assert_eq!(q["recognition"]["status_comment"], "later");
        assert_eq!(q["recognition"]["choice"], choice);
        assert_eq!(view["decisions"], json!([]));
        w.reject(
            "change-status",
            "commander",
            json!({"operation":"amend","thread":task,"comment":"later","body":"Hold"}),
        );
    }
}
