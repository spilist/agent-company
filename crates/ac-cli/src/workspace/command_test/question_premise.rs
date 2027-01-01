use super::*;
use crate::fixture::amend;

pub(super) const REQUIREMENTS: &str = "Retain the failure control and verify the consumer path.";

pub(super) fn answer(thread: &str, question: &str, basis: &Value) -> Value {
    json!({"operation":"answer","thread":thread,"question":question,"basis":basis,"body":"Installation"})
}

pub(super) fn revise(w: &Workspace, task: &str, title: &str, requirements: &str) -> Value {
    json!({"operation":"revise","task":task,"expected":thread(w,task)["basis"]["task"]["expected"],"title":title,"requirements":requirements,"consumer":"worker-b","reason":"Fixture revision."})
}

pub(super) fn change_requirements(w: &Workspace, key: &str, task: &str) {
    let changed = "Changed criteria after the question.";
    w.apply(
        key,
        "commander",
        revise(w, task, "Repair the observed journey", changed),
    );
}

#[test]
fn a_question_stays_open_and_answerable_through_everything_but_a_changed_premise() {
    let w = Workspace::new();
    let main = start(&w);
    let (mission, task) = create_work(&w, &main);
    let devices = Connection::open(w.store.join("push-devices.sqlite3")).unwrap();
    devices.execute_batch("CREATE TABLE IF NOT EXISTS devices (id TEXT PRIMARY KEY, route TEXT NOT NULL, endpoint TEXT UNIQUE, decisions INTEGER NOT NULL, comments INTEGER NOT NULL); INSERT INTO devices(id,route,endpoint,decisions,comments) VALUES ('test_device_123456','overlord','https://push.example.test/sub',1,1);").unwrap();
    let asked = w.apply("asked", "worker-a", question(&w, &task, "commander"))["result"].clone();
    let open = |step: &str| {
        let view = w.show();
        assert_eq!(view["questions"][0]["state"], "yours", "{step}");
        assert_eq!(
            view["decisions"],
            json!([{"question":"asked","thread":task,"goal":mission,"repository":"ac"}]),
            "{step}"
        );
        let status = &found(&view, "threads", "id", &task)["status"];
        assert_eq!(status["state"], "your_decision", "{step}");
    };
    let step = |key: &str, actor: &str, command: Value| {
        let result = w.apply(key, actor, command)["result"].clone();
        open(key);
        result
    };
    let expected = || thread(&w, &task)["basis"]["task"]["expected"].clone();
    let note = |body: &str| json!({"operation":"comment","thread":task,"body":body});
    open("asked");
    step("main-note", "worker-a", note("First wording."));
    step(
        "amended",
        "worker-a",
        json!({"operation":"amend","thread":task,"comment":"main-note","body":"Fixed wording."}),
    );
    step(
        "commander-note",
        "commander",
        note("Ordinary commander comment."),
    );
    let title = "Do NOT repair the journey; delete the feature";
    step(
        "renamed",
        "commander",
        revise(&w, &task, title, REQUIREMENTS),
    );
    step(
        "assigned",
        "worker-a",
        json!({"operation":"assign","thread":task,"generation":thread(&w,&task)["generation"],"expected":expected(),"session":"worker-b","reason":"Worker starts"}),
    );
    step("worker-note", "worker-b", note("Assigned worker note."));
    step("bound", "worker-b", binding(1, "worker-b"));
    w.reject(
        "open-take",
        "worker-b",
        json!({"operation":"take","task":task,"expected":expected()}),
    );
    let now = thread(&w, &task);
    step(
        "context",
        "worker-b",
        json!({"operation":"context","thread":task,"revision":now["revision"],"target":now["target"],"reason":"The conversation target changed."}),
    );
    change_requirements(&w, "flipped", &task);
    assert_eq!(w.show()["questions"][0]["state"], "stale");
    step(
        "restored",
        "commander",
        revise(&w, &task, title, REQUIREMENTS),
    );
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let sent = "SELECT COUNT(*) FROM workspace_push_outbox WHERE kind='decision' AND thread=?1";
    let sent: i64 = db.query_row(sent, [&task], |r| r.get(0)).unwrap();
    assert_eq!(sent, 1);
    assert_ne!(thread(&w, &task)["basis"], asked["response_basis"]);
    w.apply(
        "old-basis",
        "commander",
        answer(&task, "asked", &asked["response_basis"]),
    );
    assert_eq!(w.show()["questions"][0]["state"], "answered");
    assert_eq!(w.show()["decisions"], json!([]));

    w.apply("second", "worker-b", question(&w, &task, "commander"));
    w.apply("later-note", "worker-b", note("Another running note."));
    let fresh = thread(&w, &task)["basis"].clone();
    w.apply("fresh-basis", "commander", answer(&task, "second", &fresh));
    assert_eq!(w.show()["questions"][1]["state"], "answered");
}

#[test]
fn a_changed_premise_stales_the_question_for_every_basis_and_asks_main_to_repeat_it() {
    let w = Workspace::new();
    let main = start(&w);
    let (mission, task) = create_work(&w, &main);
    let concluded = w.apply("work-2", "worker-a", work(&w, &main, &mission))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let about = w.apply("about", "commander", json!({"operation":"discuss","target":{"kind":"mission","id":mission},"body":"How far does this goal reach?","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    let asked = [
        (&concluded, "commander"),
        (&task, "commander"),
        (&about, "worker-b"),
    ]
    .map(|(on, respondent)| {
        let key = format!("ask-{on}");
        let basis =
            w.apply(&key, "worker-a", question(&w, on, respondent))["result"]["response_basis"]
                .clone();
        (on, respondent, key, basis)
    });
    w.apply(
        "proposal",
        "worker-a",
        json!({"operation":"propose","thread":concluded,"basis":thread(&w,&concluded)["basis"],"title":"Observed conclusion","markdown":"The original input was considered.","critique":{"required":0,"reason":"Routine fixture conclusion","exception":null}}),
    );
    let digest = w.show()["wiki"]["proposals"][0]["digest"].clone();
    w.apply(
        "adoption",
        "worker-a",
        json!({"operation":"publish","thread":concluded,"proposal":"proposal","digest":digest}),
    );
    change_requirements(&w, "changed", &task);
    let stale = |id: &str| found(&w.show(), "questions", "id", id)["state"] == "stale";
    assert!(stale(&asked[0].2) && stale(&asked[1].2) && !stale(&asked[2].2));
    let mut intent = interpret(&w, &main);
    intent["mission"] = json!(mission);
    intent["mission_revision"] = json!(1);
    intent["intent"] = json!("A changed intent after the question.");
    w.apply("intent-changed", "worker-a", intent);
    let view = w.show();
    let revisions = view["journal"]["missions"][0]["revisions"].as_array();
    assert_eq!(revisions.unwrap().len(), 2);
    let read = |row: &&Value| row["object"] == mission;
    let read = view["interpretations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(read);
    assert_eq!(read.count(), 2);

    let standing =
        |actor: &str, id: &str| found(&w.show_as(actor), "threads", "id", id)["status"].clone();
    for (on, respondent, key, basis) in &asked {
        assert!(stale(key), "{key}");
        w.reject(&format!("old-{key}"), respondent, answer(on, key, basis));
        let fresh = &thread(&w, on)["basis"];
        w.reject(&format!("new-{key}"), respondent, answer(on, key, fresh));
        for main in ["worker-a", "worker-b"] {
            assert_eq!(
                standing(main, on),
                json!({"state":"question_stale","label":"Question must be asked again","needs_me":true,"also_needs_me":true})
            );
        }
        for w in w.show()["goals"][0]["work"].as_array().unwrap() {
            assert_eq!(w["undecided"], true);
            assert_ne!(w["holder"]["who"], "commander", "{w}");
            assert!(w["why"].as_str().unwrap().contains("asked again"), "{w}");
        }
        let commander = standing("commander", on);
        assert_ne!(commander["state"], "question_stale");
        assert_eq!(commander["needs_me"], false);
        assert_eq!(commander["also_needs_me"], false);
    }
    assert_eq!(w.show()["decisions"], json!([]));

    let mut again = question(&w, &concluded, "commander");
    again["supersedes"] = json!(asked[0].2);
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    w.apply("again", "worker-b", again);
    let view = w.show();
    let old = found(&view, "questions", "id", &asked[0].2);
    assert_eq!(old["state"], "superseded");
    assert_eq!(old["superseded_by"], "again");
    assert_eq!(view["decisions"][0]["question"], "again");

    cancel(&w, "cancel", &task);
    for actor in ["commander", "worker-a"] {
        let status = standing(actor, &task);
        assert_eq!(status["state"], "work", "{actor}");
        assert_eq!(status["label"], "Cancelled");
        assert_eq!(status["also_needs_me"], false);
    }
}

#[test]
fn only_the_named_respondent_answers_and_an_agents_answer_is_not_the_commanders_word() {
    let w = Workspace::new();
    let main = start(&w);
    let basis = w.apply("question", "worker-a", question(&w, &main, "worker-b"))["result"]["response_basis"]
        .clone();
    let mut response = answer(&main, "question", &basis);
    let longest = format!("Keep{}", "한".repeat(21_844));
    response["body"] = json!(format!("{longest}x"));
    w.reject("too-long", "worker-b", response.clone());
    response["body"] = json!(longest);
    for actor in ["commander", "worker-a"] {
        w.reject(&format!("not-{actor}"), actor, response.clone());
    }
    w.apply("other-input","commander",json!({"operation":"discuss","target":{"kind":"main"},"body":"An unrelated thread","session":null}));
    w.apply("answer", "worker-b", response.clone());
    w.apply("answer", "worker-b", response);
    let change = amend(&main, "answer", "Whole first use");
    let refused = w.command("change", "worker-b", change).output().unwrap();
    let said = String::from_utf8_lossy(&refused.stderr);
    assert!(
        !refused.status.success()
            && said.contains("An answer to a question is not amended")
            && said.contains("supersedes"),
        "{said}"
    );
    w.apply("reword", "worker-a", amend(&main, "question", "Which one?"));
    let view = w.show();
    assert_eq!(view["questions"][0]["state"], "answered");
    let recorded = found(&view, "comments", "id", "answer");
    assert_eq!(recorded["actor"], "worker-b");
    assert_eq!(recorded["body"], longest);
    assert_eq!(recorded["amended"], Value::Null);
    let mut fabricated = interpret(&w, &main);
    fabricated["source"] = recorded["source"].clone();
    w.reject("agent-as-human", "worker-a", fabricated);
}
#[test]
#[rustfmt::skip]
fn a_stale_question_does_not_block_take() {
    let w = Workspace::new(); w.open(); let task = "ws-request-task";
    w.apply("ask","commander",json!({"operation":"question","thread":task,"basis":thread(&w,task)["basis"],"body":"Q?","options":[],"respondent":"commander","affects":[],"supersedes":null}));
    w.apply("revise","commander",json!({"operation":"revise","task":task,"expected":w.basis(),"title":"T","requirements":"1. New","consumer":"commander","reason":"Changed"}));
    assert_eq!(w.show()["questions"][0]["state"], "stale");
    assert!(!w.show()["next"]["reason"].as_str().unwrap_or("").starts_with("approval_shortage"), "{}", w.show()["next"]);
    w.apply("take","worker-a",json!({"operation":"take","task":task,"expected":w.basis()}));
}
