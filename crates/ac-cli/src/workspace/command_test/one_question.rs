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
