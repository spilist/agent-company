use super::*;

#[path = "legacy_mend.rs"]
mod legacy_mend;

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
    new["supersedes"] = json!("goals");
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
    // Without a link nothing hides the earlier decision: a later question alone settles nothing.
    assert_eq!(w.show()["decisions"][0]["question"], "goals");
    assert_eq!(w.show()["questions"][0]["state"], "yours");
    w.apply("legacy-late", "commander", late);
    assert_eq!(w.show()["decisions"], json!([]));
    w.apply("new-ask", "worker-a", question(&w, &main, "commander"));
    let mut wrong = question(&w, &main, "commander");
    wrong["supersedes"] = json!("schedule");
    w.reject("wrong-target", "worker-a", wrong);
}

#[test]
fn an_unrelated_new_question_leaves_the_earlier_decision_open_and_answerable() {
    let mut w = Workspace::new();
    let main = start(&w);
    let ask = |w: &Workspace, key: &str, body: &str, supersedes: Option<&str>| {
        let mut q = question(w, &main, "commander");
        q["body"] = json!(body);
        q["supersedes"] = json!(supersedes);
        w.apply(key, "worker-a", q)["result"].clone()
    };
    let answer = |w: &Workspace, q: &Value, text: &str| {
        w.apply(
            &format!("answer-{}", q["id"].as_str().unwrap()),
            "commander",
            json!({"operation":"answer","thread":main,"question":q["id"],"basis":q["response_basis"],"body":text}),
        );
    };
    let decisions = |w: &Workspace| -> Vec<String> {
        let mut ids: Vec<String> = w.show()["decisions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| d["question"].as_str().unwrap().to_owned())
            .collect();
        ids.sort();
        ids
    };
    let a = ask(&w, "a", "Hold the first change?", None);
    let b = ask(&w, "b", "Install the second change?", None);
    assert_eq!(b["supersedes"], Value::Null);
    assert_eq!(decisions(&w), ["a", "b"]);
    // The same text again is one question; a named correction replaces the older one, even when
    // another question was asked after it.
    assert_eq!(
        ask(&w, "a-again", "Hold the first change?", None)["id"],
        "a"
    );
    let c = ask(&w, "c", "Hold the first change, after the fix?", Some("a"));
    assert_eq!(c["supersedes"], "a");
    assert_eq!(decisions(&w), ["b", "c"]);
    let stale = json!({"operation":"answer","thread":main,"question":"a","basis":a["response_basis"],"body":"Yes"});
    w.reject("a-late", "commander", stale);
    // Answer the later one first, restart, and the earlier one is still decidable and undecided.
    answer(&w, &b, "Install");
    w.stop();
    w.start();
    assert_eq!(decisions(&w), ["c"]);
    let show = w.show();
    let state = |id: &str| {
        show["questions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|q| q["id"] == id)
            .unwrap()["state"]
            .clone()
    };
    assert_eq!(state("c"), "yours");
    assert_eq!(state("b"), "answered");
    assert_eq!(state("a"), "superseded");
    // Alternate: a new question after an answer, then settle the open ones in either order.
    let d = ask(&w, "d", "Retire the old role?", None);
    assert_eq!(decisions(&w), ["c", "d"]);
    answer(&w, &d, "Keep it");
    assert_eq!(decisions(&w), ["c"]);
    answer(&w, &c, "Hold");
    assert_eq!(decisions(&w), Vec::<String>::new());
    // A stale earlier question is not replaced by an unrelated new ask: the CLI names nothing and
    // the server replaces only a stale question with the same text.
    w.reject("not-last", "worker-a", {
        let mut q = question(&w, &main, "commander");
        q["supersedes"] = json!("b");
        q
    });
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
        "removed-mend",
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
    w.apply(
        "note-after-choice",
        "commander",
        json!({"operation":"comment","thread":main,"body":"Whole first use","opinion_only":true}),
    );
    assert!(
        !inbox(&w, "worker-a")["main_brief"]["possible_answers"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["comment"] == "note-after-choice")
    );
    w.apply("literal", "worker-a", record("third"));
    assert_eq!(w.show()["questions"][0]["answer"], "third");
}

#[test]
fn main_explains_a_paraphrase_but_cannot_reverse_an_explicit_option() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, main) = create_work(&w, &main);
    w.apply("ask", "worker-a", question(&w, &main, "commander"));
    let before = thread(&w, &main);
    w.apply("delegate","worker-a",json!({"operation":"assign","thread":main,"generation":before["generation"],"expected":before["basis"]["task"]["expected"],"session":"worker-b","reason":"Delegate"}));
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
fn main_reviews_all_later_comments_in_order_without_a_language_filter() {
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
    let reviewed = |id: &str, later: &[&str]| {
        let mut cmd = recognize(&w, &task, "ask", id, choice);
        cmd["reviewed"] = json!(later);
        cmd["rationale"] = json!(
            "The commander selected this build. The follow-ups concern progress and notification."
        );
        cmd
    };
    post("before", choice);
    w.apply(
        "note-before-veto",
        "commander",
        json!({"operation":"comment","thread":task,"body":"Timing note","opinion_only":true}),
    );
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
    w.apply(
        "edit",
        "commander",
        json!({"operation":"amend","thread":task,"comment":"edited","body":"How long?"}),
    );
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
fn ordinary_install_wording_does_not_imply_a_release() {
    let w = Workspace::new();
    let main = start(&w);
    let mut ask = question(&w, &main, "commander");
    let head = "Install 1111111111111111111111111111111111111111";
    ask["options"] = json!([head, "Install locally", "Use hosted"]);
    w.apply("ask", "worker-a", ask);
    for (key, body) in [("unreported", head), ("local", "Install locally")] {
        w.apply(
            key,
            "commander",
            json!({"operation":"comment","thread":main,"body":body}),
        );
        let cmd = recognize(&w, &main, "ask", key, body);
        if body == head {
            w.reject("no-report", "worker-a", cmd);
        } else {
            w.apply("select", "worker-a", cmd);
        }
    }
    assert_eq!(w.show()["questions"][0]["answer"], "local");
}

#[test]
fn prior_review_evidence_stays_visible_and_locked() {
    let mut w = Workspace::new();
    let main = start(&w);
    w.apply("ask", "worker-a", question(&w, &main, "commander"));
    for (key, body) in [("approved", "Installation"), ("later", "Any news?")] {
        w.apply(
            key,
            "commander",
            json!({"operation":"comment","thread":main,"body":body}),
        );
    }
    let mut cmd = recognize(&w, &main, "ask", "approved", "Installation");
    cmd["reviewed"] = json!(["later"]);
    w.reject("literal-followup-needs-reason", "worker-a", cmd.clone());
    cmd["rationale"] = json!("The later message asks for progress.");
    w.apply("record", "worker-a", cmd);
    w.stop();
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute("UPDATE workspace_questions SET document=json_set(json_remove(document,'$.recognition.reviewed'),'$.recognition.status_comment','later') WHERE id='ask'", []).unwrap();
    drop(db);
    w.start();
    let view = w.show();
    w.reject(
        "rewrite",
        "commander",
        json!({"operation":"amend","thread":main,"comment":"later","body":"Changed my mind"}),
    );
    assert_eq!(
        view["questions"][0]["recognition"]["reviewed"],
        json!(["later"])
    );
}
