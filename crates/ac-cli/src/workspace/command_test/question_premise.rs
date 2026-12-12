use super::*;
use rusqlite::Connection;

fn decisions(w: &Workspace) -> Value {
    w.show()["decisions"].clone()
}

fn show_as(w: &Workspace, actor: &str) -> Value {
    super::super::success(
        std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "show"])
            .arg(&w.endpoint)
            .arg(w.credential(actor))
            .output()
            .unwrap(),
    )
}

#[test]
fn decisions_survive_main_commander_and_retro_replies_and_answer() {
    let w = Workspace::new();
    let main = start(&w);
    let (mission, task) = create_work(&w, &main);
    let asked = w.apply("asked", "worker-a", question(&w, &task, "commander"))["result"].clone();
    w.apply(
        "main-reply",
        "worker-a",
        json!({"operation":"comment","thread":task,"body":"Main reply after the question."}),
    );
    assert_eq!(w.show()["questions"][0]["state"], "yours");
    assert_eq!(
        decisions(&w),
        json!([{"question":"asked","thread":task,"goal":mission,"repository":"ac"}])
    );
    w.apply(
        "answered",
        "commander",
        json!({"operation":"answer","thread":task,"question":"asked","basis":asked["response_basis"],"body":"Installation"}),
    );
    assert_eq!(w.show()["questions"][0]["state"], "answered");

    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    w.apply("asked", "worker-a", question(&w, &task, "commander"));
    w.apply(
        "opinion",
        "commander",
        json!({"operation":"comment","thread":task,"body":"Ordinary commander comment."}),
    );
    assert_eq!(w.show()["questions"][0]["state"], "yours");
    let fresh = thread(&w, &task)["basis"].clone();
    w.apply(
        "answered",
        "commander",
        json!({"operation":"answer","thread":task,"question":"asked","basis":fresh,"body":"Whole first use"}),
    );
    assert_eq!(w.show()["questions"][0]["state"], "answered");

    let w = Workspace::new();
    let main = start(&w);
    let asked =
        w.apply("retro-asked", "worker-a", question(&w, &main, "commander"))["result"].clone();
    w.apply(
        "retro-reply",
        "worker-a",
        json!({"operation":"comment","thread":main,"body":"Main reply on the retro conversation."}),
    );
    assert_eq!(
        decisions(&w),
        json!([{"question":"retro-asked","thread":main,"goal":null,"repository":null}])
    );
    w.apply(
        "answered",
        "commander",
        json!({"operation":"answer","thread":main,"question":"retro-asked","basis":asked["response_basis"],"body":"Installation"}),
    );
    assert_eq!(decisions(&w), json!([]));
}

#[test]
fn decisions_stay_across_assign_take_report_wait_and_answer() {
    let w = Workspace::new();
    let main = start(&w);
    let (mission, task) = create_work(&w, &main);
    let asked = w.apply("asked", "worker-a", question(&w, &task, "commander"))["result"].clone();
    let listed = json!([{"question":"asked","thread":task,"goal":mission,"repository":"ac"}]);
    assert_eq!(decisions(&w), listed);
    let before = thread(&w, &task);
    w.apply(
        "assign-b",
        "worker-a",
        json!({"operation":"assign","thread":task,"generation":before["generation"],"expected":before["basis"]["task"]["expected"],"session":"worker-b","reason":"Worker starts"}),
    );
    assert_eq!(w.show()["questions"][0]["state"], "yours");
    assert_eq!(decisions(&w), listed);
    for (i, (actor, body)) in [
        ("worker-b", "Assigned worker note."),
        ("worker-a", "Main follow-up."),
        ("commander", "Commander note."),
    ]
    .into_iter()
    .enumerate()
    {
        w.apply(
            &format!("note-{i}"),
            actor,
            json!({"operation":"comment","thread":task,"body":body}),
        );
        assert_eq!(w.show()["questions"][0]["state"], "yours");
        assert_eq!(decisions(&w), listed);
    }
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    let picked = w.apply(
        "take",
        "worker-b",
        json!({"operation":"take","task":task,"expected":thread(&w,&task)["basis"]["task"]["expected"]}),
    );
    assert_eq!(w.show()["questions"][0]["state"], "yours");
    assert_eq!(decisions(&w), listed);
    let sortie = picked["result"]["key"].as_str().unwrap().to_owned();
    w.apply(
        "report",
        "worker-b",
        json!({"operation":"report","task":task,"expected":thread(&w,&task)["basis"]["task"]["expected"],"sortie":sortie,"summary":"Delivered.","evidence":[{"reference":"fixture","observation":"Done."}]}),
    );
    assert_eq!(w.show()["questions"][0]["state"], "yours");
    assert_eq!(decisions(&w), listed);
    w.apply(
        "wait",
        "worker-b",
        json!({"operation":"wait","task":task,"expected":thread(&w,&task)["basis"]["task"]["expected"],"sortie":sortie,"reason":"Waiting for the next step.","resume_when":"Next step observed.","uncertain":false}),
    );
    assert_eq!(w.show()["questions"][0]["state"], "yours");
    assert_eq!(decisions(&w), listed);
    let now = thread(&w, &task);
    w.apply(
        "context",
        "worker-b",
        json!({"operation":"context","thread":task,"revision":now["revision"],"target":now["target"],"reason":"The conversation target changed."}),
    );
    assert_eq!(w.show()["questions"][0]["state"], "yours");
    assert_eq!(decisions(&w), listed);
    w.apply(
        "answered-old",
        "commander",
        json!({"operation":"answer","thread":task,"question":"asked","basis":asked["response_basis"],"body":"Installation"}),
    );
    assert_eq!(w.show()["questions"][0]["state"], "answered");
    assert_eq!(decisions(&w), json!([]));
}

#[test]
fn assign_with_identical_requirements_stays_but_changed_requirements_go_stale() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    w.apply("asked", "worker-a", question(&w, &task, "commander"));
    let before = thread(&w, &task);
    w.apply(
        "assign-same",
        "worker-a",
        json!({"operation":"assign","thread":task,"generation":before["generation"],"expected":before["basis"]["task"]["expected"],"session":"worker-b","reason":"Worker starts"}),
    );
    assert_eq!(w.show()["questions"][0]["state"], "yours");
    let fresh = thread(&w, &task)["basis"].clone();
    w.apply(
        "answered-fresh",
        "commander",
        json!({"operation":"answer","thread":task,"question":"asked","basis":fresh,"body":"Whole first use"}),
    );
    assert_eq!(w.show()["questions"][0]["state"], "answered");

    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    let stale = w.apply("asked", "worker-a", question(&w, &task, "commander"))["result"].clone();
    w.apply(
        "revise-title-only",
        "commander",
        json!({"operation":"revise","task":task,"expected":thread(&w,&task)["basis"]["task"]["expected"],"title":"A new title only","requirements":"Retain the failure control and verify the consumer path.","consumer":"worker-b","reason":"Title only."}),
    );
    assert_eq!(w.show()["questions"][0]["state"], "yours");
    w.apply(
        "revise-changed",
        "commander",
        json!({"operation":"revise","task":task,"expected":thread(&w,&task)["basis"]["task"]["expected"],"title":"A new title only","requirements":"Changed criteria after the question.","consumer":"worker-b","reason":"The requirements changed."}),
    );
    assert_eq!(w.show()["questions"][0]["state"], "stale");
    w.reject("answer-old", "commander", json!({"operation":"answer","thread":task,"question":"asked","basis":stale["response_basis"],"body":"Installation"}));
    w.reject("answer-fresh", "commander", json!({"operation":"answer","thread":task,"question":"asked","basis":thread(&w,&task)["basis"],"body":"Installation"}));
}

#[test]
fn stale_is_visible_to_main_when_reported() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    w.apply("asked", "worker-a", question(&w, &task, "commander"));
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    let picked = w.apply(
        "take",
        "worker-b",
        json!({"operation":"take","task":task,"expected":thread(&w,&task)["basis"]["task"]["expected"]}),
    );
    let sortie = picked["result"]["key"].as_str().unwrap().to_owned();
    w.apply(
        "report",
        "worker-b",
        json!({"operation":"report","task":task,"expected":thread(&w,&task)["basis"]["task"]["expected"],"sortie":sortie,"summary":"Delivered.","evidence":[{"reference":"fixture","observation":"Done."}]}),
    );
    assert_eq!(thread(&w, &task)["status"]["state"], "your_decision");
    w.apply(
        "revise-changed",
        "commander",
        json!({"operation":"revise","task":task,"expected":thread(&w,&task)["basis"]["task"]["expected"],"title":"Repair the observed journey","requirements":"Changed criteria after the question.","consumer":"worker-b","reason":"The requirements changed."}),
    );
    assert_eq!(w.show()["questions"][0]["state"], "stale");
    let standing = |view: &Value| {
        view["threads"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == task)
            .unwrap()["status"]
            .clone()
    };
    let commander = standing(&w.show());
    assert_ne!(commander["state"], "question_stale");
    for actor in ["worker-a", "worker-b"] {
        let main_view = standing(&show_as(&w, actor));
        assert_eq!(main_view["state"], "question_stale", "{actor}");
        assert_eq!(main_view["needs_me"], true, "{actor}");
        assert_eq!(main_view["also_needs_me"], true, "{actor}");
    }
    let mut again = question(&w, &task, "commander");
    again["supersedes"] = json!("asked");
    w.apply("re-asked", "worker-b", again);
    assert_eq!(w.show()["questions"][0]["state"], "superseded");
    assert_eq!(w.show()["questions"][1]["state"], "yours");
    assert_eq!(decisions(&w).as_array().unwrap().len(), 1);
}

#[test]
fn cancelled_work_does_not_show_stale() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    w.apply("asked", "worker-a", question(&w, &task, "commander"));
    w.apply(
        "revise-changed",
        "commander",
        json!({"operation":"revise","task":task,"expected":thread(&w,&task)["basis"]["task"]["expected"],"title":"Repair the observed journey","requirements":"Changed criteria after the question.","consumer":"worker-b","reason":"The requirements changed."}),
    );
    assert_eq!(w.show()["questions"][0]["state"], "stale");
    cancel(&w, "cancel", &task);
    let status = thread(&w, &task)["status"].clone();
    assert_eq!(status["state"], "work");
    assert_eq!(status["label"], "Cancelled");
    assert_eq!(status["needs_me"], false);
    assert_eq!(status["also_needs_me"], false);
    assert_eq!(decisions(&w), json!([]));
}

#[test]
fn amendment_keeps_the_question_current_and_answer_binds() {
    let w = Workspace::new();
    let main = start(&w);
    let q = w.apply("question", "worker-a", question(&w, &main, "commander"))["result"].clone();
    w.apply(
        "note",
        "worker-a",
        json!({"operation":"comment","thread":main,"body":"First wording."}),
    );
    w.apply(
        "fix",
        "worker-a",
        json!({"operation":"amend","thread":main,"comment":"note","body":"Fixed wording."}),
    );
    assert_eq!(w.show()["questions"][0]["state"], "yours");
    w.apply("answer", "commander", json!({"operation":"answer","thread":main,"question":"question","basis":q["response_basis"],"body":"Installation"}));
    assert_eq!(w.show()["questions"][0]["state"], "answered");
}

#[test]
fn answer_accepts_old_and_fresh_bases_but_neither_after_drift() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    w.apply("first", "worker-a", question(&w, &task, "commander"));
    w.apply(
        "note",
        "worker-a",
        json!({"operation":"comment","thread":task,"body":"Running note."}),
    );
    let fresh = thread(&w, &task)["basis"].clone();
    assert_eq!(w.show()["questions"][0]["state"], "yours");
    w.apply(
        "answer-first",
        "commander",
        json!({"operation":"answer","thread":task,"question":"first","basis":fresh,"body":"Installation"}),
    );
    assert_eq!(w.show()["questions"][0]["state"], "answered");
    let mut other = question(&w, &task, "commander");
    other["body"] = json!("Which boundary should the second observation cover?");
    let second = w.apply("second", "worker-a", other)["result"].clone();
    w.apply(
        "second-note",
        "worker-a",
        json!({"operation":"comment","thread":task,"body":"Another running note."}),
    );
    assert_ne!(thread(&w, &task)["basis"], second["response_basis"]);
    w.apply(
        "answer-second",
        "commander",
        json!({"operation":"answer","thread":task,"question":"second","basis":second["response_basis"],"body":"Whole first use"}),
    );
    assert_eq!(w.show()["questions"][1]["state"], "answered");

    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    let asked = w.apply("asked", "worker-a", question(&w, &task, "commander"))["result"].clone();
    w.apply(
        "revise-changed",
        "commander",
        json!({"operation":"revise","task":task,"expected":thread(&w,&task)["basis"]["task"]["expected"],"title":"Repair the observed journey","requirements":"Changed criteria after the question.","consumer":"worker-b","reason":"The requirements changed."}),
    );
    assert_eq!(w.show()["questions"][0]["state"], "stale");
    w.reject("answer-old", "commander", json!({"operation":"answer","thread":task,"question":"asked","basis":asked["response_basis"],"body":"Installation"}));
    w.reject("answer-fresh", "commander", json!({"operation":"answer","thread":task,"question":"asked","basis":thread(&w,&task)["basis"],"body":"Installation"}));
}

#[test]
fn decision_notification_goes_out_once_despite_reply_comments() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    let devices = Connection::open(w.store.join("push-devices.sqlite3")).unwrap();
    devices.execute_batch("CREATE TABLE IF NOT EXISTS devices (id TEXT PRIMARY KEY, route TEXT NOT NULL, endpoint TEXT UNIQUE, decisions INTEGER NOT NULL, comments INTEGER NOT NULL); INSERT INTO devices(id,route,endpoint,decisions,comments) VALUES ('test_device_123456','overlord','https://push.example.test/sub',1,1);").unwrap();
    w.apply("asked", "worker-a", question(&w, &task, "commander"));
    w.apply(
        "reply1",
        "worker-a",
        json!({"operation":"comment","thread":task,"body":"Main reply."}),
    );
    w.apply(
        "reply2",
        "commander",
        json!({"operation":"comment","thread":task,"body":"Commander opinion."}),
    );
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let count: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM workspace_push_outbox WHERE kind='decision' AND thread=?1",
            [&task],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(count, 1);
}

#[test]
fn mission_revision_makes_the_question_stale() {
    let w = Workspace::new();
    let main = start(&w);
    let (mission, _task) = create_work(&w, &main);
    let about = w.apply("about", "commander", json!({"operation":"discuss","target":{"kind":"mission","id":mission},"body":"How far does this goal reach?","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    w.apply("asked", "worker-a", question(&w, &about, "commander"));
    w.apply(
        "revise-mission",
        "worker-a",
        json!({"operation":"interpret","thread":main,"basis":thread(&w,&main)["basis"],"mission":mission,"mission_revision":1,"title":"First use works","intent":"A changed intent after the question.","source":w.show()["comments"][0]["source"],"reason":"The mission changed."}),
    );
    assert_eq!(w.show()["questions"][0]["state"], "stale");
}

#[test]
fn a_question_binds_actor_origin_and_premise_without_invalidating_other_threads() {
    let w = Workspace::new();
    let main = start(&w);
    let q = w.apply("question", "worker-a", question(&w, &main, "worker-b"))["result"].clone();
    let response = json!({"operation":"answer","thread":main,"question":"question","basis":q["response_basis"],"body":"Installation"});
    w.reject("wrong-person", "commander", response.clone());
    w.apply("other-input","commander",json!({"operation":"discuss","target":{"kind":"main"},"body":"An unrelated thread","session":null}));
    w.apply("answer", "worker-b", response.clone());
    w.apply("answer", "worker-b", response);
    let view = w.show();
    let answer = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "answer")
        .unwrap();
    assert_eq!(answer["actor"], "worker-b");
    let mut fabricated = interpret(&w, &main);
    fabricated["source"] = answer["source"].clone();
    w.reject("agent-as-human", "worker-a", fabricated);
    let q = w.apply(
        "next-question",
        "worker-a",
        question(&w, &main, "commander"),
    )["result"]
        .clone();
    w.apply(
        "new-input",
        "commander",
        json!({"operation":"comment","thread":main,"body":"Wait, there is a new constraint."}),
    );
    // New input alone does not stale the question: the answer still binds.
    w.apply(
        "premise-answer",
        "commander",
        json!({"operation":"answer","thread":main,"question":"next-question","basis":q["response_basis"],"body":"Whole first use"}),
    );
    let view = w.show();
    assert_eq!(view["questions"][1]["state"], "answered");
    let (_, task) = create_work(&w, &main);
    let q2 = w.apply(
        "third-question",
        "worker-a",
        question(&w, &task, "commander"),
    )["result"]
        .clone();
    w.apply(
        "require-revise",
        "commander",
        json!({"operation":"revise","task":task,"expected":thread(&w,&task)["basis"]["task"]["expected"],"title":"Repair the observed journey","requirements":"Changed criteria after the question.","consumer":"worker-b","reason":"The requirements changed."}),
    );
    assert_eq!(w.show()["questions"][2]["state"], "stale");
    w.reject("stale-answer-old","commander",json!({"operation":"answer","thread":task,"question":"third-question","basis":q2["response_basis"],"body":"Whole first use"}));
    w.reject("stale-answer-fresh","commander",json!({"operation":"answer","thread":task,"question":"third-question","basis":thread(&w,&task)["basis"],"body":"Whole first use"}));
    let mut repaired = question(&w, &task, "commander");
    repaired["supersedes"] = json!("third-question");
    w.apply("revised-question", "worker-a", repaired);
    let view = w.show();
    let third = view["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["id"] == "third-question")
        .unwrap();
    assert_eq!(third["superseded_by"], "revised-question");
    let revised = view["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["id"] == "revised-question")
        .unwrap();
    assert_eq!(revised["current"], true);
}

#[test]
fn title_rename_keeps_the_question_current_and_answer_binds() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    let asked = w.apply("asked", "worker-a", question(&w, &task, "commander"))["result"].clone();
    w.apply(
        "revise-title-only",
        "commander",
        json!({"operation":"revise","task":task,"expected":thread(&w,&task)["basis"]["task"]["expected"],"title":"Do NOT repair the journey; delete the feature","requirements":"Retain the failure control and verify the consumer path.","consumer":"worker-b","reason":"Title only."}),
    );
    assert_eq!(w.show()["questions"][0]["state"], "yours");
    w.apply(
        "answered",
        "commander",
        json!({"operation":"answer","thread":task,"question":"asked","basis":asked["response_basis"],"body":"Installation"}),
    );
    assert_eq!(w.show()["questions"][0]["state"], "answered");
}

#[test]
fn adopted_conclusion_stales_an_open_question() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    let asked = w.apply("asked", "worker-a", question(&w, &task, "commander"))["result"].clone();
    let before = thread(&w, &task)["basis"]["previous"].clone();
    w.apply(
        "proposal",
        "worker-a",
        json!({"operation":"propose","thread":task,"basis":thread(&w,&task)["basis"],"title":"Observed conclusion","markdown":"The original input was considered.","critique":{"required":0,"reason":"Routine fixture conclusion","exception":null}}),
    );
    let digest = w.show()["wiki"]["proposals"][0]["digest"].clone();
    w.apply(
        "adoption",
        "worker-a",
        json!({"operation":"publish","thread":task,"proposal":"proposal","digest":digest}),
    );
    assert_ne!(thread(&w, &task)["basis"]["previous"], before);
    assert_eq!(w.show()["questions"][0]["state"], "stale");
    w.reject("answer-old", "commander", json!({"operation":"answer","thread":task,"question":"asked","basis":asked["response_basis"],"body":"Installation"}));
    w.reject("answer-fresh", "commander", json!({"operation":"answer","thread":task,"question":"asked","basis":thread(&w,&task)["basis"],"body":"Installation"}));
}
