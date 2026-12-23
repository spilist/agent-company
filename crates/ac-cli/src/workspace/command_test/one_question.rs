use super::{question_premise::answer, *};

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
fn answering_the_replacement_never_revives_an_earlier_decision() {
    let w = Workspace::new();
    let main = start(&w);
    let first = w.apply("goals", "worker-a", question(&w, &main, "commander"))["result"].clone();
    let repeated = w.apply("repeat", "worker-a", question(&w, &main, "commander"));
    assert_eq!(repeated["result"]["id"], "goals");
    say(&w, "opinion", "commander", &main, "Keep the time.");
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
    w.reject(
        "late",
        "commander",
        answer(&main, "goals", &first["response_basis"]),
    );
    w.reject(
        "old",
        "worker-a",
        withdraw(&main, "goals", "Already settled"),
    );
    let confirm = answer(&main, "schedule", &next["response_basis"]);
    w.apply("confirm", "commander", confirm);
    assert_eq!(w.show()["decisions"], json!([]));
    w.reject(
        "closed",
        "worker-a",
        withdraw(&main, "schedule", "Already settled"),
    );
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
    let ask = |id: &str, options: Value| {
        let mut q = question(&w, &task, "commander");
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
    );
    post("early", "commander", "설치 승인");
    let mut ambiguous = recognize(&w, &task, "ambiguous", "early", choice);
    ambiguous["rationale"] = json!("This reason cannot disambiguate multiple versions.");
    w.reject("multiple", "worker-a", ambiguous);
    ask("install", json!([choice, "Hold"]));
    let record = |id: &str| {
        let mut cmd = recognize(&w, &task, "install", id, choice);
        cmd["rationale"] = json!("The commander confirmed this report's only offered build.");
        cmd
    };
    w.reject("before", "worker-a", record("early"));
    post("yes", "commander", "이 버전으로 올리고 마무리해 주세요");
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
fn main_explains_a_paraphrase_but_cannot_reverse_an_explicit_option() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, main) = create_work(&w, &main);
    w.apply("ask", "worker-a", question(&w, &main, "commander"));
    let before = thread(&w, &main);
    w.apply("delegate","worker-a",json!({"operation":"assign","thread":main,"generation":before["generation"],"expected":before["basis"]["task"]["expected"],"session":"worker-b","reason":"Delegate"}));
    say(&w, "explicit", "commander", &main, "Whole first use");
    let mut reversed = recognize(&w, &main, "ask", "explicit", "Installation");
    reversed["rationale"] = json!("I want a narrower scope.");
    w.reject("override", "worker-a", reversed);

    let words = "설치부터 첫 사용이 끝날 때까지 전부 봐줘";
    say(&w, "paraphrase", "commander", &main, words);
    let mut cmd = recognize(&w, &main, "ask", "paraphrase", "Whole first use");
    w.reject("no-explanation", "worker-a", cmd.clone());
    cmd["rationale"] = json!("  ");
    w.reject("empty-explanation", "worker-a", cmd.clone());
    cmd["rationale"] = json!("The comment asks for every step through the end of first use.");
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
fn main_reviews_all_later_comments_in_order_without_a_language_filter() {
    let (w, task) = reported_install();
    let choice = "Install 1111111111111111111111111111111111111111";
    let mut q = question(&w, &task, "commander");
    q["options"] = json!([choice, "Hold"]);
    w.apply("ask", "worker-a", q);
    let post = |id: &str, body: &str| say(&w, id, "commander", &task, body);
    let reviewed = |id: &str, later: &[&str]| {
        let mut cmd = recognize(&w, &task, "ask", id, choice);
        cmd["reviewed"] = json!(later);
        cmd["rationale"] = json!(
            "The commander selected this build. The follow-ups concern progress and notification."
        );
        cmd
    };
    post("before", choice);
    note(&w, "note-before-veto", &task, "Timing note");
    post("wait", "Hold");
    post("second", "Any news?");
    w.reject("skip", "worker-a", reviewed("before", &["second"]));
    w.reject(
        "override",
        "worker-a",
        reviewed("before", &["wait", "second"]),
    );
    post("first", choice);
    post("edited", "Wait");
    edit(&w, "edit", &task, "edited", "How long?");
    w.reject(
        "edited-followup",
        "worker-a",
        reviewed("first", &["edited"]),
    );
    post("approved", "Adelante con esta versión.");
    post("later", "진행 상황은 어때?");
    let stale = reviewed("approved", &["later"]);
    post("notify", "Let me know when done.");
    w.reject("stale", "worker-a", stale);
    w.reject(
        "unordered",
        "worker-a",
        reviewed("approved", &["notify", "later"]),
    );
    w.reject("missing", "worker-a", reviewed("approved", &["later"]));
    let cmd = reviewed("approved", &["later", "notify"]);
    let receipt = w.apply("record", "worker-a", cmd.clone());
    assert_eq!(receipt, w.apply("record", "worker-a", cmd));
    let view = w.show();
    let q = &view["questions"][0];
    assert_eq!(q["answer"], "approved");
    assert_eq!(q["recognition"]["reviewed"], json!(["later", "notify"]));
    assert_eq!(q["recognition"]["choice"], choice);
    assert_eq!(view["decisions"], json!([]));
    w.reject(
        "change-status",
        "commander",
        json!({"operation":"amend","thread":task,"comment":"later","body":"Hold"}),
    );
}

#[test]
fn only_the_latest_unedited_commander_text_is_recognized() {
    let w = Workspace::new();
    let main = start(&w);
    w.apply("ask", "worker-a", question(&w, &main, "commander"));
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

    // Without options the whole text is the answer.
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

    // An installation needs a report. Other wording that starts with Install does not.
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
    let (_, task) = create_work(&w, &main);
    let ask = |id: &str, thread: &str, body: &str| {
        let mut q = question(&w, thread, "commander");
        q["body"] = json!(body);
        w.apply(id, "worker-a", q)["result"].clone()
    };
    let first = ask("replaced", &main, "Keep the goals?");
    ask("reviewed", &main, "Keep the schedule?");
    say(&w, "approved", "commander", &main, "Installation");
    say(&w, "later", "commander", &main, "Any news?");
    let mut cmd = recognize(&w, &main, "reviewed", "approved", "Installation");
    cmd["reviewed"] = json!(["later"]);
    w.reject("literal-followup-needs-reason", "worker-a", cmd.clone());
    cmd["rationale"] = json!("The later message asks for progress.");
    w.apply("record", "worker-a", cmd);
    ask("open", &task, "Which boundary?");
    say(&w, "redo", "commander", &task, "Redo this decision.");
    let aside = w.apply("aside", "commander", json!({"operation":"discuss","target":{"kind":"main"},"body":"A separate matter","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    ask("withdrawn", &aside, "Which one?");
    let reason = withdraw(&aside, "withdrawn", "No longer needed.");
    w.apply("withdraw", "commander", reason);
    w.stop();
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute_batch(
        r#"UPDATE workspace_questions SET supersedes=NULL,document=json_set(json_remove(document,'$.recognition.reviewed'),'$.supersedes',NULL,'$.recognition.status_comment','later') WHERE id='reviewed';
           UPDATE workspace_questions SET document=json_set(document,'$.mending',json('true'),'$.mend_reason','Wording is unclear.') WHERE id IN ('open','withdrawn');
           UPDATE workspace_requests SET request=json_set(request,'$.command',json('{"operation":"request_mend","question":"open","reason":"Wording is unclear."}')) WHERE key='redo';"#,
    )
    .unwrap();
    drop(db);
    w.start();
    let view = w.show();
    let q = |id: &str| found(&view, "questions", "id", id);
    assert_eq!(q("replaced")["state"], "superseded");
    assert_eq!(q("reviewed")["recognition"]["reviewed"], json!(["later"]));
    assert_eq!(q("open")["state"], "yours");
    assert_eq!(q("withdrawn")["state"], "withdrawn");
    assert_eq!(q("withdrawn")["withdrawal"]["reason"], "No longer needed.");
    for id in ["open", "withdrawn"] {
        assert!(q(id).get("mending").is_none() && q(id).get("mend_reason").is_none());
    }
    let redo = found(&view, "comments", "id", "redo");
    assert_eq!(redo["body"], "Redo this decision.");
    let board = w.show_in_view("commander", "board");
    assert_eq!(found(&board, "questions", "id", "open")["state"], "yours");
    let waiting = w.show_as("worker-a");
    let waiting = found(&waiting, "questions", "id", "open");
    assert_eq!(waiting["state"], "waiting");
    for (thread, id, state) in [(&task, "open", "yours"), (&aside, "withdrawn", "withdrawn")] {
        let mut context = ureq::get(format!(
            "{}/api/question-context?thread={thread}",
            w.endpoint
        ))
        .header("authorization", w.authorization("commander"))
        .call()
        .unwrap();
        let context: Value = context.body_mut().read_json().unwrap();
        assert_eq!(
            (&context["id"], &context["state"]),
            (&json!(id), &json!(state))
        );
    }
    assert_eq!(view["decisions"].as_array().unwrap().len(), 1);
    assert_eq!(view["decisions"][0]["question"], "open");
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
