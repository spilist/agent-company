use super::super::super::*;
use super::super::start;

fn thread_view(w: &Workspace, id: &str) -> Value {
    w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == id)
        .unwrap()
        .clone()
}

fn say(w: &Workspace, key: &str, actor: &str, thread: &str, body: &str) -> String {
    w.apply(
        key,
        actor,
        json!({"operation":"comment","thread":thread,"body":body}),
    )["result"]["comment"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn mission(w: &Workspace, tid: &str) -> String {
    let source = w.show()["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["thread"] == tid && c["actor"] == "commander")
        .unwrap()["source"]
        .clone();
    w.apply(
        "goal",
        "worker-a",
        json!({"operation":"interpret","thread":tid,"basis":thread_view(w,tid)["basis"],"mission":null,"mission_revision":null,"title":"Recent goal","intent":"Keep replies attached.","source":source,"reason":"Interpret the request"}),
    )["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn work(w: &Workspace, key: &str, tid: &str, goal: &str, source: Option<&str>) -> String {
    let mut command = json!({"operation":"work","thread":tid,"basis":thread_view(w,tid)["basis"],"mission":goal,"mission_revision":1,"title":"Finish the request","requirements":"Keep exact reply linkage.","consumer":"worker-a","session":null});
    if let Some(source) = source {
        command["in_reply_to"] = json!(source);
    }
    w.apply(key, "worker-a", command)["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn take_work(w: &Workspace, task: &str, tag: &str) -> String {
    let expected = thread_view(w, task)["basis"]["task"]["expected"].clone();
    w.apply(
        &format!("{tag}-take"),
        "worker-a",
        json!({"operation":"take","task":task,"expected":expected}),
    )["result"]["key"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn accept(w: &Workspace, task: &str, tag: &str) {
    let sortie = take_work(w, task, tag);
    finish_work(w, task, tag, &sortie);
}

fn finish_work(w: &Workspace, task: &str, tag: &str, sortie: &str) {
    let expected = thread_view(w, task)["basis"]["task"]["expected"].clone();
    let report = w.apply(&format!("{tag}-report"), "worker-a", json!({"operation":"report","task":task,"expected":expected,"sortie":sortie,"summary":"Ready.","evidence":[{"reference":"fixture","observation":"Delivered."}]}));
    let expected = thread_view(w, task)["basis"]["task"]["expected"].clone();
    w.apply(&format!("{tag}-assess"), "worker-a", json!({"operation":"assess","task":task,"expected":expected,"report":report["result"]["key"],"verdict":"accept","summary":"Accepted.","evidence":[{"reference":"fixture","observation":"Counterexample: Wrong reply.\nRuled out by reading the exact outcome."}]}));
}

#[test]
fn plain_posts_and_an_answer_to_only_one_request_leave_the_other_open() {
    let w = Workspace::new();
    let main = start(&w);
    say(&w, "ack", "worker-a", &main, "Checking");
    assert_eq!(thread_view(&w, &main)["done"], json!(false));
    say(&w, "second", "commander", &main, "Second ask");
    for (id, source, done) in [("one", "intent", false), ("two", "second", true)] {
        w.apply(
            id,
            "worker-a",
            json!({"operation":"comment","thread":main,"body":"Answer","in_reply_to":source}),
        );
        assert_eq!(thread_view(&w, &main)["done"], json!(done));
    }
    say(&w, "third", "commander", &main, "Correction");
    assert_eq!(thread_view(&w, &main)["done"], json!(false));
}

#[test]
fn work_running_vs_accepted_and_declined_require_reasons() {
    for accepted in [false, true] {
        let w = Workspace::new();
        let main = start(&w);
        let goal = mission(&w, &main);
        let task = work(&w, "work", &main, &goal, Some("intent"));
        assert_eq!(thread_view(&w, &main)["finished"], json!(false));
        if accepted {
            accept(&w, &task, "flow");
            assert_eq!(thread_view(&w, &main)["finished"], json!(true));
        }
    }
    let w = Workspace::new();
    let main = start(&w);
    w.apply("declined", "worker-a", json!({"operation":"comment","thread":main,"body":"Not doing that.","in_reply_to":"intent","outcome":"declined","reason":"Outside scope."}));
    let view = w.show();
    assert_eq!(view["message_outcomes"][0]["kind"], json!("declined"));
    assert_eq!(thread_view(&w, &main)["finished"], json!(true));
}

#[test]
fn stale_and_promise_digests_and_amended_opening_requests() {
    let w = Workspace::new();
    let main = start(&w);
    w.apply(
        "first",
        "worker-a",
        json!({"operation":"comment","thread":main,"body":"First answer.","in_reply_to":"intent"}),
    );
    assert_eq!(thread_view(&w, &main)["finished"], json!(true));
    w.apply(
        "edit",
        "commander",
        json!({"operation":"amend","thread":main,"comment":"intent","body":"Edited request"}),
    );
    assert_eq!(thread_view(&w, &main)["finished"], json!(false));
    let digest = w.show()["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "intent")
        .unwrap()["amended"]["digest"]
        .clone();
    w.apply("promise", "worker-a", json!({"operation":"promise","thread":main,"source":"intent","body":"I will handle the edit.","deadline":"2099-01-01T00:00:00Z"}));
    let view = w.show();
    let outcome = view["message_outcomes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["source"] == "intent" && o["reference"] == "promise")
        .unwrap();
    assert_eq!(outcome["digest"], digest);
    assert_eq!(thread_view(&w, &main)["finished"], json!(false));
}

#[test]
fn task_opening_identity_and_followups_and_unseen_read_cannot_fold() {
    let w = Workspace::new();
    start(&w);
    let opened = w.apply("open", "commander", json!({"operation":"open","title":"Direct task","body":"Do the task","requirements":"Finish it.","session":"worker-a","consumer":"worker-a"}));
    let direct = opened["result"]["object"].as_str().unwrap().to_owned();
    accept(&w, &direct, "direct");
    assert_eq!(thread_view(&w, &direct)["finished"], json!(true));
    let legacy = w.apply("legacy-thread", "commander", json!({"operation":"discuss","target":{"kind":"task","id":direct},"body":"Legacy opening request","session":"worker-a"}))["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_ne!(legacy, direct);
    let legacy_reply = say(
        &w,
        "legacy-reply",
        "worker-a",
        &legacy,
        "A reply in the legacy thread",
    );
    let legacy_view = w.show();
    let legacy_said = legacy_view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == legacy_reply)
        .unwrap();
    assert_eq!(legacy_said.get("reply_to"), None);
    assert_eq!(thread_view(&w, &legacy)["finished"], json!(false));
    let opened_by_agent = w.apply("open-agent", "worker-a", json!({"operation":"open","title":"Agent task","body":"Agent opening","requirements":"Finish it.","session":"worker-a","consumer":"worker-a"}));
    let agent_task = opened_by_agent["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let followup = say(
        &w,
        "followup",
        "commander",
        &agent_task,
        "A follow-up before acceptance",
    );
    accept(&w, &agent_task, "agent");
    assert_eq!(thread_view(&w, &agent_task)["finished"], json!(false));
    let key = std::fs::read_to_string(w.credential("commander")).unwrap();
    let folded = w.http.put(format!("{}/api/conversation-fold", w.endpoint))
        .header("authorization", format!("Bearer {}", key.trim()))
        .send_json(json!({"thread":agent_task,"digest":thread_view(&w,&agent_task)["coverage"]["digest"],"revision":0})).unwrap();
    assert_eq!(folded.status().as_u16(), 200);
    assert_eq!(thread_view(&w, &agent_task)["done"], json!(false));
    w.apply("reply-task","worker-a",json!({"operation":"comment","thread":agent_task,"body":"Handled follow-up","in_reply_to":followup}));
    assert_eq!(thread_view(&w, &agent_task)["finished"], json!(true));
    let opened_for_edit = w.apply("open-edit", "commander", json!({"operation":"open","title":"Edited opening","body":"Original body","requirements":"Finish it.","session":"worker-a","consumer":"worker-a"}));
    let edited = opened_for_edit["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    accept(&w, &edited, "edited");
    assert_eq!(thread_view(&w, &edited)["finished"], json!(true));
    let opening = w.show()["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["thread"] == edited && c["actor"] == "commander")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    w.apply(
        "amend-open",
        "commander",
        json!({"operation":"amend","thread":edited,"comment":opening,"body":"Amended body"}),
    );
    assert_eq!(thread_view(&w, &edited)["finished"], json!(false));
}

#[test]
fn explicit_outcome_digest_is_current_only_for_the_amended_text() {
    let w = Workspace::new();
    let main = start(&w);
    w.apply("reply", "worker-a", json!({"operation":"comment","thread":main,"body":"Answer to original.","in_reply_to":"intent","outcome":"answered"}));
    assert_eq!(thread_view(&w, &main)["finished"], json!(true));
    w.apply(
        "amend",
        "commander",
        json!({"operation":"amend","thread":main,"comment":"intent","body":"Edited text"}),
    );
    assert_eq!(thread_view(&w, &main)["finished"], json!(false));
    let answer = json!({"operation":"comment","thread":main,"body":"Answer to edit.","in_reply_to":"intent"});
    let receipt = w.apply("edited-answer", "worker-a", answer.clone());
    assert_eq!(thread_view(&w, &main)["finished"], json!(true));
    w.apply(
        "edit-again",
        "commander",
        json!({"operation":"amend","thread":main,"comment":"intent","body":"Another edit"}),
    );
    assert_eq!(thread_view(&w, &main)["finished"], json!(false));
    assert_eq!(w.apply("edited-answer", "worker-a", answer), receipt);
    assert_eq!(thread_view(&w, &main)["finished"], json!(false));
    say(
        &w,
        "response",
        "worker-a",
        &main,
        "Answer to the second edit.",
    );
    assert_eq!(thread_view(&w, &main)["finished"], json!(false));
    w.apply("link", "worker-a", json!({"operation":"message_outcome","thread":main,"source":"intent","kind":"answered","reference":"response"}));
    assert_eq!(thread_view(&w, &main)["finished"], json!(true));
}

#[test]
fn accepted_work_settles_only_the_edit_it_was_linked_to() {
    let w = Workspace::new();
    let main = start(&w);
    let goal = mission(&w, &main);
    w.apply(
        "amend",
        "commander",
        json!({"operation":"amend","thread":main,"comment":"intent","body":"Edited request"}),
    );
    let task = work(&w, "linked", &main, &goal, Some("intent"));
    assert_eq!(thread_view(&w, &main)["finished"], json!(false));
    accept(&w, &task, "linked");
    assert_eq!(thread_view(&w, &main)["finished"], json!(true));
    w.apply(
        "edit-again",
        "commander",
        json!({"operation":"amend","thread":main,"comment":"intent","body":"Another edit"}),
    );
    assert_eq!(thread_view(&w, &main)["finished"], json!(false));
}

#[test]
fn open_promise_against_a_decision_answer_keeps_an_agent_started_thread_unfinished() {
    let w = Workspace::new();
    start(&w);
    let thread = w.apply(
        "agent-thread",
        "worker-a",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"Which road?","session":"worker-a"}),
    )["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    let asked = w.apply(
        "ask",
        "worker-a",
        json!({"operation":"question","thread":thread,"basis":thread_view(&w,&thread)["basis"],"body":"Choose A or B.","options":["A","B"],"respondent":"commander","affects":[],"supersedes":null}),
    )["result"]
        .clone();
    let answer = w.apply(
        "answer",
        "commander",
        json!({"operation":"answer","thread":thread,"question":asked["id"],"basis":asked["response_basis"],"body":"A"}),
    );
    let answer_id = answer["result"]["answer"].as_str().unwrap().to_owned();
    assert_eq!(thread_view(&w, &thread)["finished"], json!(true));
    w.apply(
        "promise",
        "worker-a",
        json!({"operation":"promise","thread":thread,"source":answer_id,"body":"Deliver A tomorrow.","deadline":"2099-01-01T00:00:00Z"}),
    );
    assert_eq!(thread_view(&w, &thread)["finished"], json!(false));
    assert_eq!(thread_view(&w, &thread)["done"], json!(false));
    w.apply(
        "withdraw",
        "worker-a",
        json!({"operation":"resolve_promise","thread":thread,"promise":"promise","evidence":null,"reason":"No longer needed."}),
    );
    assert_eq!(thread_view(&w, &thread)["finished"], json!(true));
    assert_eq!(thread_view(&w, &thread)["done"], json!(true));
}

#[test]
fn an_open_promise_survives_amendment_and_keeps_a_current_answer_unfinished() {
    let w = Workspace::new();
    let main = start(&w);
    w.apply(
        "promise",
        "worker-a",
        json!({"operation":"promise","thread":main,"source":"intent","body":"Deliver the original.","deadline":"2099-01-01T00:00:00Z"}),
    );
    w.apply(
        "amend",
        "commander",
        json!({"operation":"amend","thread":main,"comment":"intent","body":"Edited request"}),
    );
    w.apply(
        "answer",
        "worker-a",
        json!({"operation":"comment","thread":main,"body":"Answer to the edited request.","in_reply_to":"intent"}),
    );
    assert_eq!(thread_view(&w, &main)["finished"], json!(false));
    assert_eq!(thread_view(&w, &main)["done"], json!(false));
    w.apply(
        "withdraw",
        "worker-a",
        json!({"operation":"resolve_promise","thread":main,"promise":"promise","evidence":null,"reason":"Superseded by the edit."}),
    );
    assert_eq!(thread_view(&w, &main)["finished"], json!(true));
    assert_eq!(thread_view(&w, &main)["done"], json!(true));
}

#[test]
fn edited_answer_cannot_hide_unfinished_work_on_earlier_text() {
    let w = Workspace::new();
    let main = start(&w);
    let goal = mission(&w, &main);
    let task = work(&w, "linked", &main, &goal, Some("intent"));
    let sortie = take_work(&w, &task, "linked");
    w.apply(
        "edit",
        "commander",
        json!({"operation":"amend","thread":main,"comment":"intent","body":"Updated request"}),
    );
    w.apply(
        "answer",
        "worker-a",
        json!({"operation":"comment","thread":main,"in_reply_to":"intent","body":"Current answer"}),
    );
    let view = thread_view(&w, &main);
    assert_eq!(view["finished"], false);
    assert_eq!(view["done"], false);
    finish_work(&w, &task, "linked", &sortie);
    assert_eq!(thread_view(&w, &main)["finished"], true);
}
