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

fn accept(w: &Workspace, task: &str, tag: &str) {
    let expected = thread_view(w, task)["basis"]["task"]["expected"].clone();
    let sortie = w.apply(
        &format!("{tag}-take"),
        "worker-a",
        json!({"operation":"take","task":task,"expected":expected}),
    )["result"]["key"]
        .as_str()
        .unwrap()
        .to_owned();
    let expected = thread_view(w, task)["basis"]["task"]["expected"].clone();
    let report = w.apply(&format!("{tag}-report"), "worker-a", json!({"operation":"report","task":task,"expected":expected,"sortie":sortie,"summary":"Ready.","evidence":[{"reference":"fixture","observation":"Delivered."}]}));
    let expected = thread_view(w, task)["basis"]["task"]["expected"].clone();
    w.apply(&format!("{tag}-assess"), "worker-a", json!({"operation":"assess","task":task,"expected":expected,"report":report["result"]["key"],"verdict":"accept","summary":"Accepted.","evidence":[{"reference":"fixture","observation":"Counterexample: Wrong reply.\nRuled out by reading the exact outcome."}]}));
}

#[test]
fn plain_reply_attaches_to_its_request_and_ordinary_completion_reopens() {
    let w = Workspace::new();
    let main = start(&w);
    let reply = say(&w, "reply", "worker-a", &main, "The plain reply");
    let view = w.show();
    let said = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == reply)
        .unwrap();
    assert_eq!(said["reply_to"], json!("intent"));
    assert_eq!(thread_view(&w, &main)["finished"], json!(true));
    assert_eq!(thread_view(&w, &main)["done"], json!(true));
    w.apply(
        "next",
        "commander",
        json!({"operation":"comment","thread":main,"body":"A later request"}),
    );
    assert_eq!(thread_view(&w, &main)["finished"], json!(false));
    assert_eq!(thread_view(&w, &main)["done"], json!(false));
    let second = say(&w, "reply-two", "worker-b", &main, "A later reply");
    let view = w.show();
    let said = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == second)
        .unwrap();
    assert_eq!(said["reply_to"], json!("next"));
    assert_eq!(thread_view(&w, &main)["finished"], json!(true));
}

#[test]
fn two_pending_requests_are_not_guessed_and_question_answers_are_excluded() {
    let w = Workspace::new();
    let main = start(&w);
    w.apply(
        "second",
        "commander",
        json!({"operation":"comment","thread":main,"body":"Another request"}),
    );
    let mystery = say(&w, "mystery", "worker-a", &main, "Which request is this?");
    let view = w.show();
    let said = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == mystery)
        .unwrap();
    assert_eq!(said["reply_to"], json!("second"));
    assert_eq!(thread_view(&w, &main)["finished"], json!(false));
    let other = w.apply("thread", "worker-a", json!({"operation":"discuss","target":{"kind":"main"},"body":"A question thread","session":null}))["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    let asked = w.apply("ask", "worker-a", json!({"operation":"question","thread":other,"basis":thread_view(&w,&other)["basis"],"body":"Which route?","options":["A","B"],"respondent":"commander","affects":[],"supersedes":null}));
    let answer = w.apply("answer", "commander", json!({"operation":"answer","thread":other,"question":asked["result"]["id"],"basis":asked["result"]["response_basis"],"body":"A"}));
    let answer_id = answer["result"]["answer"].as_str().unwrap();
    let view = w.show();
    let answered = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == answer_id)
        .unwrap();
    assert_eq!(answered.get("reply_to"), None);
    assert_eq!(thread_view(&w, &other)["finished"], json!(true));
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
    assert_eq!(thread_view(&w, &main)["finished"], json!(true));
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
    assert_eq!(thread_view(&w, &legacy)["finished"], json!(true));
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
    let reply = say(
        &w,
        "reply-task",
        "worker-a",
        &agent_task,
        "Handled follow-up",
    );
    let view = w.show();
    assert_eq!(
        view["comments"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == reply)
            .unwrap()["reply_to"],
        json!(followup)
    );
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
fn plain_replies_require_no_intervening_commander_comment_and_show_all_in_the_interval() {
    let w = Workspace::new();
    let main = start(&w);
    w.apply("question-thread", "worker-a", json!({"operation":"question","thread":main,"basis":thread_view(&w,&main)["basis"],"body":"Choose?","options":["A","B"],"respondent":"commander","affects":[],"supersedes":null}));
    let asked = w.show()["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["thread"] == main)
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let question = w.show()["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["thread"] == main)
        .unwrap()["response_basis"]
        .clone();
    w.apply(
        "decision",
        "commander",
        json!({"operation":"answer","thread":main,"question":asked,"basis":question,"body":"A"}),
    );
    let after = say(
        &w,
        "reply-after-decision",
        "worker-a",
        &main,
        "Reply after a decision answer",
    );
    let view = w.show();
    let said = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == after)
        .unwrap();
    assert_eq!(said.get("reply_to"), None);
    assert_eq!(thread_view(&w, &main)["finished"], json!(false));

    let w = Workspace::new();
    let main = start(&w);
    let ack = say(&w, "ack", "worker-a", &main, "Acknowledged; answer follows");
    let answer = say(&w, "answer", "worker-a", &main, "The full answer");
    let view = w.show();
    for id in [&ack, &answer] {
        let said = view["comments"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == *id)
            .unwrap();
        assert_eq!(said["reply_to"], json!("intent"));
    }
    assert_eq!(thread_view(&w, &main)["finished"], json!(true));
}

#[test]
fn legacy_landing_review_is_not_a_plain_reply_and_ordinary_done_ignores_seen_digest() {
    let w = Workspace::new();
    let main = start(&w);
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest) SELECT 'landing-review-legacy',thread,'worker-a','Automatic review record',recorded_at,source,digest FROM workspace_comments WHERE id='intent'",
        [],
    ).unwrap();
    let reply = say(&w, "reply", "worker-a", &main, "The actual answer");
    let view = w.show();
    let legacy = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "landing-review-legacy")
        .unwrap();
    let actual = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == reply)
        .unwrap();
    assert_eq!(legacy.get("reply_to"), None);
    assert_eq!(actual["reply_to"], json!("intent"));
    assert_eq!(thread_view(&w, &main)["finished"], json!(true));
    let key = std::fs::read_to_string(w.credential("commander")).unwrap();
    let coverage = thread_view(&w, &main)["coverage"]["digest"].clone();
    let folded = w
        .http
        .put(format!("{}/api/conversation-fold", w.endpoint))
        .header("authorization", format!("Bearer {}", key.trim()))
        .send_json(json!({"thread":main,"digest":coverage,"revision":0}))
        .unwrap();
    assert_eq!(folded.status().as_u16(), 200);
    w.apply(
        "later-agent",
        "worker-a",
        json!({"operation":"comment","thread":main,"body":"A later agent update"}),
    );
    assert_eq!(thread_view(&w, &main)["finished"], json!(true));
    assert_eq!(thread_view(&w, &main)["done"], json!(true));
    w.apply(
        "new-commander",
        "commander",
        json!({"operation":"comment","thread":main,"body":"A new commander request"}),
    );
    assert_eq!(thread_view(&w, &main)["finished"], json!(false));
    assert_eq!(thread_view(&w, &main)["done"], json!(false));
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
    let view = w.show();
    let digest = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "intent")
        .unwrap()["amended"]["digest"]
        .as_str()
        .unwrap()
        .to_owned();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute("UPDATE workspace_requests SET request=json_set(request,'$.command.reply_digest',?1) WHERE key='reply'", [&digest]).unwrap();
    assert_eq!(thread_view(&w, &main)["finished"], json!(true));
    db.execute("UPDATE workspace_requests SET request=json_set(request,'$.command.reply_digest','old-digest') WHERE key='reply'", []).unwrap();
    assert_eq!(thread_view(&w, &main)["finished"], json!(false));
}

#[test]
fn attribution_excludes_non_reply_notices_reviews_and_non_responders() {
    let w = Workspace::new();
    let main = start(&w);
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let insert = |id: &str, actor: &str, source: &str, report: Option<&str>| {
        db.execute(
            "INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest,report) SELECT ?1,thread,?2,'Automatic record',recorded_at,?3,digest,?4 FROM workspace_comments WHERE id='intent'",
            rusqlite::params![id, actor, source, report],
        ).unwrap();
    };
    let kinds: Vec<String> = db
        .prepare("SELECT source FROM workspace_comments WHERE id='intent'")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .map(|r| r.unwrap())
        .collect();
    let source = kinds.first().unwrap().clone();
    let mut notice_value: Value = serde_json::from_str(&source).unwrap();
    notice_value["kind"] = json!("report_notice");
    let notice = notice_value.to_string();
    insert("landing-review-legacy", "worker-a", &source, None);
    insert("auto-close-one", "worker-a", &source, None);
    insert("duty-occurrence-one", "worker-a", &source, None);
    insert("premortem-one", "worker-a", &source, None);
    insert("main-pm-one", "worker-a", &source, None);
    insert("report-card-one", "worker-a", &source, Some("report"));
    insert("controller-one", "controller", &source, None);
    insert("watcher-one", "unregistered-watcher", &source, None);
    insert("notice-one", "worker-a", &notice, None);
    let reply = say(&w, "reply", "worker-a", &main, "The real reply");
    let view = w.show();
    for id in [
        "landing-review-legacy",
        "auto-close-one",
        "duty-occurrence-one",
        "premortem-one",
        "main-pm-one",
        "report-card-one",
        "controller-one",
        "watcher-one",
        "notice-one",
    ] {
        let row = view["comments"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == id)
            .unwrap();
        assert_eq!(row.get("reply_to"), None, "{id}");
    }
    let actual = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == reply)
        .unwrap();
    assert_eq!(actual["reply_to"], json!("intent"));
}
