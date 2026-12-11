use super::Workspace;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::{fs, os::unix::fs::PermissionsExt};
#[path = "conversation_helpers.rs"]
mod conversation_helpers;
use conversation_helpers::{create_mission, upload_image};
#[path = "decisions.rs"]
mod decisions;
#[path = "intent.rs"]
mod intent;
#[path = "partition_tests.rs"]
mod partition_tests;
#[path = "promise_tests.rs"]
mod promise_tests;
#[path = "push_delivery.rs"]
mod push_delivery;
#[path = "push_events.rs"]
mod push_events;
#[path = "question_premise.rs"]
mod question_premise;
fn start(w: &Workspace) -> String {
    let thread=w.apply("intent","commander",json!({"operation":"discuss","target":{"kind":"main"},"body":"Own this product's first-use journey, including the next eligible case. These two enrolled sessions may replace main within the same scope.","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    w.apply("commission","commander",json!({"operation":"commission","role":"main","sessions":["worker-a","worker-b"],"scope":{"kind":"company"},"capabilities":["create","work","manage","assess","publish"],"source":w.show()["comments"][0]["source"],"reason":"Bounded fixture standing responsibility"}));
    w.apply("bind-a", "worker-a", binding(0, "worker-a"));
    thread
}
fn binding(generation: u64, session: &str) -> Value {
    json!({"operation":"bind","commission":"commission","generation":generation,"session":session,"reason":"Reconstruct outstanding responsibilities within the enrolled set","evidence":[{"reference":"fixture provider enrollment","observation":"The named session is registered and the expected generation was read."}]})
}
fn thread(w: &Workspace, id: &str) -> Value {
    w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == id)
        .unwrap()
        .clone()
}
fn frame(w: &Workspace, id: &str) -> Value {
    json!({"operation":"frame","thread":id,"basis":thread(w,id)["basis"],"title":"First use","summary":"An agent interpretation, not the user's original words.","next":"Observe the actual journey and repair its cause.","attention":"owner","links":[],"evidence":[]})
}
fn interpret(w: &Workspace, id: &str) -> Value {
    json!({"operation":"interpret","thread":id,"basis":thread(w,id)["basis"],"mission":null,"mission_revision":null,"title":"First use works","intent":"Make the actual conversation journey usable without per-case operator dispatch.","source":w.show()["comments"][0]["source"],"reason":"Interpret the preserved standing intent"})
}
fn work(w: &Workspace, id: &str, mission: &str) -> Value {
    json!({"operation":"work","thread":id,"basis":thread(w,id)["basis"],"mission":mission,"mission_revision":1,"title":"Repair the observed journey","requirements":"Retain the failure control and verify the consumer path.","consumer":"worker-b","session":null})
}
fn question(w: &Workspace, id: &str, respondent: &str) -> Value {
    json!({"operation":"question","thread":id,"basis":thread(w,id)["basis"],"body":"Which boundary should this observation cover?","options":["Installation","Whole first use"],"respondent":respondent,"affects":[],"supersedes":null})
}

fn create_work(w: &Workspace, main: &str) -> (String, String) {
    let mission = w.apply("goal", "worker-a", interpret(w, main))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let task = w.apply("work", "worker-a", work(w, main, &mission))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    (mission, task)
}

#[test]
fn installed_command_descriptions_construct_authenticated_requests_without_a_checkout() {
    let w = Workspace::new();
    start(&w);
    let describe = super::success(
        std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "describe", "bind", "revoke_commission"])
            .current_dir(w.directory.path())
            .output()
            .unwrap(),
    );
    let from_guide = |description: &Value, values: Value| {
        let mut command = serde_json::Map::new();
        command.insert("operation".into(), description["operation"].clone());
        for name in description["fields"].as_object().unwrap().keys() {
            command.insert(name.clone(), values.get(name).unwrap().clone());
        }
        Value::Object(command)
    };
    let bind = from_guide(&describe["commands"][0], binding(1, "worker-b"));
    let mut incomplete = bind.clone();
    incomplete.as_object_mut().unwrap().remove("generation");
    w.reject("missing-generation", "worker-b", incomplete);
    w.apply("described-bind", "worker-b", bind);
    assert_eq!(w.show()["commissions"][0]["session"], "worker-b");
    let revoke = from_guide(
        &describe["commands"][1],
        json!({"commission":"commission","reason":"The described operation still requires commander authority."}),
    );
    let mut wrong_name = revoke.clone();
    wrong_name["operation"] = json!("revokecommission");
    w.reject("wrong-wire-name", "commander", wrong_name);
    w.reject("description-is-not-authority", "worker-b", revoke.clone());
    w.apply("described-revoke", "commander", revoke);
    assert!(!w.show()["commissions"][0]["revoked_at"].is_null());
    let unknown = std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "describe", "not_an_operation"])
        .current_dir(w.directory.path())
        .output()
        .unwrap();
    assert!(!unknown.status.success());
    assert!(unknown.stdout.is_empty());
}

#[test]
fn ordinary_text_becomes_source_linked_work_without_forms_and_sibling_threads_remain_independent() {
    let w = Workspace::new();
    let main = start(&w);
    let other=w.apply("sibling","commander",json!({"operation":"discuss","target":{"kind":"main"},"body":"A separate discussion under the same parent","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    assert!(w.show()["journal"]["tasks"].as_array().unwrap().is_empty());
    let original = w.show()["comments"][0].clone();
    w.apply("frame-a", "worker-a", frame(&w, &main));
    w.apply("frame-b", "worker-a", frame(&w, &other));
    let sibling = thread(&w, &other)["basis"].clone();
    let (mission, task) = create_work(&w, &main);
    assert_eq!(thread(&w, &task)["route_role"], "main");
    let stale = frame(&w, &main);
    w.apply("correction","commander",json!({"operation":"comment","thread":main,"body":"Only installation, not the whole onboarding journey."}));
    w.reject("stale-frame", "worker-a", stale);
    assert_eq!(thread(&w, &other)["basis"], sibling);
    let mut correction = interpret(&w, &main);
    correction["mission"] = json!(mission);
    correction["mission_revision"] = json!(1);
    correction["intent"] = json!("Installation only");
    correction["source"] = w.show()["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "correction")
        .unwrap()["source"]
        .clone();
    w.apply("correct-goal", "worker-a", correction);
    assert_eq!(w.show()["comments"][0], original);
    assert_eq!(
        w.show()["journal"]["missions"][0]["revisions"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(w.show()["journal"]["tasks"][0]["state"]["revision"], 2);
    assert_eq!(w.show()["interpretations"].as_array().unwrap().len(), 3);
}

#[test]
fn replacement_fences_old_authority_and_sorties_without_capturing_explicit_routes() {
    let w = Workspace::new();
    let main = start(&w);
    let fixed=w.apply("fixed","commander",json!({"operation":"discuss","target":{"kind":"main"},"body":"This explicitly addresses A, not the main role.","session":"worker-a"}))["result"]["thread"].as_str().unwrap().to_owned();
    let (_, task) = create_work(&w, &main);
    let picked=w.apply("take-a","worker-a",json!({"operation":"take","task":task,"expected":thread(&w,&task)["basis"]["task"]["expected"]}));
    let old = thread(&w, &task)["basis"]["task"]["expected"].clone();
    let replacement = w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    assert_eq!(
        w.apply("bind-b", "worker-b", binding(1, "worker-b")),
        replacement
    );
    w.reject("delayed-bind", "worker-a", binding(1, "worker-a"));
    assert_eq!(thread(&w, &main)["session"], "worker-b");
    assert_eq!(thread(&w, &fixed)["session"], "worker-a");
    assert_eq!(thread(&w, &fixed)["route_role"], Value::Null);
    w.reject("old-authority", "worker-a", frame(&w, &main));
    w.apply("reconstruct", "worker-b", frame(&w, &main));
    w.apply("fence-sortie","worker-b",json!({"operation":"revise","task":task,"expected":old,"title":"Repair the observed journey","requirements":"Reconcile previous work before taking its next step.","consumer":"worker-b","reason":"Read old sortie and effect records after main replacement"}));
    w.reject("late-report","worker-a",json!({"operation":"report","task":task,"expected":old,"sortie":picked["result"]["key"],"summary":"A delayed old report","evidence":[{"reference":"fixture","observation":"Old report is no longer current"}]}));
    let next=w.apply("take-b","worker-b",json!({"operation":"take","task":task,"expected":thread(&w,&task)["basis"]["task"]["expected"]}));
    assert_eq!(next["authority"]["kind"], "commission");
    assert_eq!(next["authority"]["generation"], 2);
    assert_eq!(
        w.show()["journal"]["tasks"][0]["sorties"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    w.apply("revoke","commander",json!({"operation":"revoke_commission","commission":"commission","reason":"The standing envelope is withdrawn"}));
    w.reject("revoked-frame", "worker-b", frame(&w, &main));
    w.reject("revoked-bind", "worker-a", binding(2, "worker-a"));
    assert_eq!(thread(&w, &main)["session"], Value::Null);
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
fn a_successor_reconciles_both_fileless_and_written_publications_using_original_authority() {
    for (written, returning) in [(false, false), (true, false), (false, true), (true, true)] {
        let w = Workspace::new();
        let main = start(&w);
        let propose = |w: &Workspace| json!({"operation":"propose","thread":main,"basis":thread(w,&main)["basis"],"title":"Standing responsibility","markdown":"The source and current scope remain explicit.","critique":{"required":0,"reason":"Routine fixture conclusion","exception":null}});
        w.apply("proposal-a", "worker-a", propose(&w));
        let p = w.show()["wiki"]["proposals"][0].clone();
        let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
        if written {
            db.execute_batch("CREATE TRIGGER interrupt_adoption BEFORE INSERT ON workspace_wiki_heads BEGIN SELECT RAISE(ABORT,'qualification interruption'); END;").unwrap();
        } else {
            fs::create_dir(w.store.join("wiki")).unwrap();
            fs::set_permissions(w.store.join("wiki"), fs::Permissions::from_mode(0o500)).unwrap();
        }
        w.reject("publish-a","worker-a",json!({"operation":"publish","thread":main,"proposal":"proposal-a","digest":p["digest"]}));
        let pending = w.show()["wiki"]["publications"][0].clone();
        assert_eq!(pending["state"], "pending");
        let path = w.store.join(pending["path"].as_str().unwrap());
        let bytes = fs::read(&path).ok();
        assert_eq!(bytes.is_some(), written);
        if written {
            db.execute_batch("DROP TRIGGER interrupt_adoption;")
                .unwrap();
        } else {
            fs::set_permissions(w.store.join("wiki"), fs::Permissions::from_mode(0o700)).unwrap();
        }
        w.apply("replacement", "worker-b", binding(1, "worker-b"));
        let successor = if returning {
            w.apply("returning-owner", "worker-a", binding(2, "worker-a"));
            "worker-a"
        } else {
            "worker-b"
        };
        let resolution=w.apply("reconcile",successor,json!({"operation":"reconcile","thread":main,"publication":"publish-a","reason":"Resolve using its original binding, even if the original actor has since returned under a new generation"}));
        assert_eq!(resolution["result"]["state"], "superseded");
        assert_eq!(fs::read(&path).ok(), bytes);
        assert_eq!(
            w.show()["wiki"]["publications"][0]["authority"],
            json!({"kind":"commission","id":"commission","generation":1})
        );
        w.apply("proposal-b", successor, propose(&w));
        let p = w.stored_proposal("proposal-b");
        w.apply("publish-b",successor,json!({"operation":"publish","thread":main,"proposal":"proposal-b","digest":p["digest"]}));
        assert_eq!(w.show()["wiki"]["publications"][1]["state"], "published");
    }
}

#[test]
fn concurrent_bindings_have_one_winner_and_replay_does_not_advance_its_generation() {
    use std::process::Stdio;
    let mut w = Workspace::new();
    start(&w);
    let command = binding(1, "worker-b");
    let mut first = w.command("race-one", "worker-b", command.clone());
    let mut second = w.command("race-two", "worker-b", command.clone());
    let first = first
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let second = second
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let results = [
        first.wait_with_output().unwrap(),
        second.wait_with_output().unwrap(),
    ];
    assert_eq!(results.iter().filter(|r| r.status.success()).count(), 1);
    let winner = if results[0].status.success() {
        "race-one"
    } else {
        "race-two"
    };
    let receipt: Value =
        serde_json::from_slice(&results.iter().find(|r| r.status.success()).unwrap().stdout)
            .unwrap();
    w.stop();
    w.start();
    assert_eq!(w.apply(winner, "worker-b", command), receipt);
    assert_eq!(w.show()["commissions"][0]["generation"], 2);
}

fn inbox(w: &Workspace, session: &str) -> Value {
    super::success(
        std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "inbox"])
            .arg(&w.endpoint)
            .arg(w.credential(session))
            .arg(session)
            .output()
            .unwrap(),
    )
}
fn found<'a>(view: &'a Value, list: &str, key: &str, id: &str) -> &'a Value {
    view[list]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item[key] == id)
        .unwrap()
}
fn cancel(w: &Workspace, key: &str, task: &str) {
    w.apply(key,"commander",json!({"operation":"cancel","task":task,"expected":thread(w,task)["basis"]["task"]["expected"],"reason":"The work is no longer needed."}));
}
fn current(w: &Workspace, id: &str) -> Value {
    thread(w, id)["interpretation"].clone()
}

#[test]
fn the_board_reads_currency_goals_standing_and_questions_from_the_journal_for_its_viewer() {
    let w = Workspace::new();
    let main = start(&w);
    let (mission, task) = create_work(&w, &main);
    assert_eq!(thread(&w, &main)["interpretation"], Value::Null);
    assert_eq!(thread(&w, &task)["status"]["label"], "Ready for pickup");
    let plain = w.apply("plain","commander",json!({"operation":"discuss","target":{"kind":"main"},"body":"A conversation nobody has interpreted.","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    assert_eq!(thread(&w, &plain)["status"]["state"], "awaiting");
    w.apply("frame", "worker-a", frame(&w, &main));
    assert_eq!(current(&w, &main), json!({"frame":"frame","current":true}));
    assert_eq!(thread(&w, &main)["status"]["state"], "awaiting");
    assert_eq!(
        w.show()["goals"],
        json!([{"mission":mission,"repository":"ac","title":"First use works","closed":false,"met":0,"dropped":0,"untouched":true,"work":[{"task":task,"repository":"ac","title":"Repair the observed journey","judge":"worker-b","phase":"ready","label":"Ready for pickup","standing":"Ready for pickup","undecided":false,"conditions":[{"text":"Repair the observed journey","square":"unmet"}]}]}])
    );
    w.apply(
        "more",
        "commander",
        json!({"operation":"comment","thread":main,"body":"One more constraint."}),
    );
    assert_eq!(current(&w, &main), json!({"frame":"frame","current":false}));
    w.apply("frame-again", "worker-a", frame(&w, &main));
    assert_eq!(
        current(&w, &main),
        json!({"frame":"frame-again","current":true})
    );

    let side = w.apply("side","commander",json!({"operation":"discuss","target":{"kind":"main"},"body":"A second conversation that only links the goal.","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    let other = w.apply("other","commander",json!({"operation":"open","title":"Unrelated work","body":"Unrelated request","requirements":"Stay apart.","session":null,"consumer":"commander"}))["result"]["object"].as_str().unwrap().to_owned();
    let mut linked = frame(&w, &side);
    linked["links"] = json!([{"kind":"mission","id":mission}]);
    w.apply("frame-side", "worker-a", linked);
    w.apply("frame-other", "worker-a", frame(&w, &other));
    let direct = thread(&w, &other);
    assert_eq!(direct["interpretation"]["current"], true);
    assert_eq!(direct["status"]["label"], "Work · Ready for pickup");
    cancel(&w, "cancel-other", &other);
    assert_eq!(thread(&w, &other)["basis"], direct["basis"]);
    assert_eq!(current(&w, &other)["current"], false);
    assert_eq!(current(&w, &side)["current"], true);
    assert_eq!(current(&w, &main)["current"], true);

    let before = thread(&w, &main);
    cancel(&w, "cancel", &task);
    let after = thread(&w, &main);
    assert_eq!(after["basis"], before["basis"]);
    assert_eq!(
        after["interpretation"],
        json!({"frame":"frame-again","current":false})
    );
    assert_eq!(
        after["status"],
        json!({"state":"new_input","label":"New input to consider","needs_me":false,"also_needs_me":false})
    );
    assert_eq!(current(&w, &side)["current"], false);
    let view = w.show();
    assert_eq!(found(&view, "goals", "mission", &mission)["closed"], true);
    assert_eq!(thread(&w, &task)["status"]["label"], "Cancelled");
    let goal = found(&view, "goals", "mission", &mission);
    assert_eq!((&goal["met"], &goal["dropped"]), (&json!(0), &json!(1)));
    assert_eq!(goal["work"][0]["label"], "Cancelled");
    assert_eq!(goal["work"][0]["undecided"], false);

    let mut asked = question(&w, &main, "commander");
    asked["affects"] = json!([{"kind":"task","id":task}]);
    w.apply("ask", "worker-a", asked);
    let view = w.show();
    let asked = &found(&view, "goals", "mission", &mission)["work"][0];
    assert_eq!(
        (&asked["undecided"], &asked["standing"]),
        (&json!(true), &json!("Your decision"))
    );
    assert_eq!(
        inbox(&w, "worker-a")["goals"][0]["work"][0]["standing"],
        "Undecided · Cancelled"
    );
    assert_eq!(view["questions"][0]["state"], "yours");
    assert_eq!(
        thread(&w, &main)["status"],
        json!({"state":"your_decision","label":"Your decision","needs_me":true,"also_needs_me":false})
    );
    assert_eq!(inbox(&w, "worker-a")["questions"][0]["state"], "waiting");
    let marks: Vec<_> = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["thread"] == main.as_str())
        .map(|c| c["mark"].clone())
        .collect();
    assert_eq!(marks, [json!("covered"), json!("covered"), json!("recent")]);
    w.apply(
        "later",
        "commander",
        json!({"operation":"comment","thread":main,"body":"Here is my opinion."}),
    );
    assert_eq!(w.show()["questions"][0]["state"], "yours");
    w.apply("revoke","commander",json!({"operation":"revoke_commission","commission":"commission","reason":"The standing receiver is gone."}));
    assert_eq!(thread(&w, &plain)["session"], Value::Null);
    assert_eq!(thread(&w, &plain)["status"]["label"], "Needs an owner");
}
#[test]
fn a_session_inbox_reads_the_same_board_as_the_whole_workspace() {
    let w = Workspace::new();
    let main = start(&w);
    let mission = create_mission(&w, &main);
    let routed = |key: &str, session: &str| {
        let mut command = work(&w, &main, &mission);
        command["session"] = json!(session);
        w.apply(key, "worker-a", command)["result"]["object"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let mine = routed("mine", "worker-a");
    let theirs = routed("theirs", "worker-b");
    assert_eq!(w.show()["goals"][0]["untouched"], true);
    w.apply("ask-theirs", "worker-a", question(&w, &theirs, "commander"));
    assert_eq!(w.show()["goals"][0]["untouched"], false);
    w.apply("frame", "worker-a", frame(&w, &main));
    cancel(&w, "cancel-mine", &mine);
    w.apply("frame-again", "worker-a", frame(&w, &main));
    w.apply("revise","commander",json!({"operation":"revise","task":theirs,"expected":thread(&w,&theirs)["basis"]["task"]["expected"],"title":"Changed","requirements":"Changed criteria","consumer":"worker-b","reason":"Intent clarified"}));
    let narrowed = inbox(&w, "worker-a");
    let asked = |goals: &Value| {
        goals[0]["work"].as_array().unwrap().iter().any(|t| {
            t["task"] == theirs.as_str() && t["undecided"] == true && t["title"] == "Changed"
        })
    };
    assert!(asked(&narrowed["goals"]));
    assert!(
        narrowed["journal"]["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .all(|t| t["id"] != theirs.as_str())
    );
    for actor in ["worker-a", "commander"] {
        let whole = super::success(
            std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
                .args(["workspace", "show"])
                .arg(&w.endpoint)
                .arg(w.credential(actor))
                .output()
                .unwrap(),
        );
        let here = found(&whole, "threads", "id", &main);
        assert_eq!(
            here["interpretation"],
            json!({"frame":"frame-again","current":false})
        );
        assert_eq!(found(&whole, "goals", "mission", &mission)["closed"], false);
        if actor == "worker-a" {
            assert_eq!(found(&narrowed, "threads", "id", &main), here);
            assert_eq!(narrowed["goals"], whole["goals"]);
        }
    }
}

#[path = "work_sources_test.rs"]
mod work_sources_test;

#[path = "resume_fence_test.rs"]
mod resume_fence_test;
