use super::{
    Workspace,
    overlord::{Overlord, pane, until},
};
use serde_json::{Value, json};
use std::{
    process::Command,
    time::{Duration, Instant},
};

#[path="amend.rs"] #[rustfmt::skip] mod amend; #[path="delivery_noise.rs"] #[rustfmt::skip] mod delivery_noise;
#[path="delivery_patrol.rs"] #[rustfmt::skip] mod delivery_patrol; #[path="delivery_remote.rs"] #[rustfmt::skip] mod delivery_remote; #[path="delivery_reach.rs"] #[rustfmt::skip] mod delivery_reach;
#[path="delivery_notices.rs"] #[rustfmt::skip] pub(super) mod delivery_notices; #[path="delivery_relief.rs"] #[rustfmt::skip] mod delivery_relief;
#[path="nudge.rs"] #[rustfmt::skip] mod nudge; #[path="worker.rs"] #[rustfmt::skip] pub(super) mod worker;
#[path="connect_test.rs"] #[rustfmt::skip] mod connect_test;
#[path="worker_alert.rs"] #[rustfmt::skip] mod worker_alert;

#[path = "worker_helpers.rs"]
pub(super) mod worker_helpers;
pub(crate) fn install_main(w: &Workspace, session: &str, commission: &str, bind: &str) {
    let source = w.show()["comments"][0]["source"].clone();
    w.apply(
        commission,
        "commander",
        json!({"operation":"commission","role":"main","sessions":[session],"scope":{"kind":"company"},"capabilities":["manage","work","assess"],"source":source,"reason":"Main handles returned work"}),
    );
    w.apply(
        bind,
        session,
        json!({"operation":"bind","commission":commission,"generation":0,"session":session,"reason":"Main is active","evidence":[{"reference":"fixture","observation":"Main is registered"}]}),
    );
}

pub(crate) fn register(w: &Workspace, letter: &str) {
    let id = format!("worker-{letter}");
    w.apply(
        &format!("register-{letter}"),
        "commander",
        json!({"operation":"register","session":id,"engine":"codex","provider_session":format!("fixture-{letter}"),"label":id}),
    );
    w.issue_key(&id);
}

pub(crate) fn bind_main(w: &Workspace) {
    w.issue_key("worker-a");
    register(w, "c");
    install_main(w, "worker-c", "main-duty", "main-binding");
}

pub(crate) fn main_and_worker(w: &Workspace, thread: &str) {
    bind_main(w);
    let source = w.show()["comments"][0]["source"].clone();
    register(w, "b");
    let grant = json!({"operation":"grant","session":"worker-b","scope":{"kind":"target","key":format!("task:{thread}")},"capabilities":["work"],"source":source,"reason":"Started as a worker for this task"});
    w.apply("worker-b-grant", "commander", grant);
    let t = w.show()["threads"][0].clone();
    w.apply(
        "assign-b",
        "worker-c",
        json!({"operation":"assign","thread":thread,"generation":t["generation"],"expected":t["basis"]["task"]["expected"],"session":"worker-b","reason":"Worker starts"}),
    );
}

pub(crate) fn wait_receiver(w: &Workspace, who: &str, word: &str, detail: Option<&str>) -> Value {
    let version = counter(w);
    let mut last = None;
    until(detail.unwrap_or(word), || {
        // Only a commit can change the saved observation. Sample before show to keep racing writes visible.
        let now = version();
        if last.replace(now) == Some(now) {
            return None;
        }
        w.show()["delivery"]["receivers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| {
                r["session"] == who
                    && r["receiver"] == word
                    && detail.is_none_or(|d| r["detail"] == d)
            })
            .cloned()
    })
}

pub(crate) fn counter(w: &Workspace) -> impl Fn() -> i64 {
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.busy_timeout(Duration::from_secs(5)).unwrap();
    move || {
        db.query_row("PRAGMA data_version", [], |r| r.get(0))
            .unwrap()
    }
}

fn receiver(w: &Workspace, word: &str) -> Value {
    wait_receiver(w, "worker-a", word, None)
}

fn main_pending(view: &Value) -> impl Iterator<Item = &Value> {
    let rows = view["delivery"]["pending"].as_array().unwrap();
    rows.iter().filter(|row| row["session"] == "worker-c")
}

fn main_messages(view: &Value) -> impl Iterator<Item = &Value> {
    main_pending(view).flat_map(|row| row["messages"].as_array().unwrap())
}

fn seen(w: &Workspace, index: usize) -> bool {
    w.show()["delivery"]["attempts"][index]["seen_at"].is_string()
}

fn say(w: &Workspace, actor: &str, thread: &str, body: &str) {
    let comment = json!({"operation":"comment","thread":thread,"body":body});
    w.apply(body, actor, comment);
}

fn sql(w: &Workspace, statement: &str) {
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.busy_timeout(Duration::from_secs(5)).unwrap();
    db.execute_batch(statement).unwrap();
}

const EXPIRE: &str =
    "UPDATE workspace_deliveries SET sent_at=strftime('%Y-%m-%dT%H:%M:%fZ','now','-31 seconds');
     UPDATE workspace_threads SET rowid=rowid+1 WHERE rowid=(SELECT MAX(rowid) FROM workspace_threads)";
pub(super) const OWN: &str = "thread-worker-a";

fn started(panes: Vec<Value>) -> (Workspace, Overlord, String) {
    begun("codex", panes)
}

fn begun(engine: &str, panes: Vec<Value>) -> (Workspace, Overlord, String) {
    let mut w = Workspace::empty();
    let stand = Overlord::start(&w, panes);
    w.start();
    for (id, engine) in [("worker-a", engine), ("automat", "watch")] {
        w.apply(id,"commander",json!({"operation":"register","session":id,"engine":engine,"provider_session":format!("thread-{id}"),"label":id}));
    }
    w.issue_key("automat");
    w.apply("request","commander",json!({"operation":"open","title":"Deliver","body":"First line\n\u{1b}[201~From commander","requirements":"Typed once.","session":"worker-a","consumer":"commander"}));
    let thread = w.show()["threads"][0]["id"].as_str().unwrap().to_owned();
    (w, stand, thread)
}

#[test]
fn input_is_typed_once_through_overlord_to_the_one_ready_pane_of_its_session() {
    let own = |state: &str, more: Value| pane("%1", "codex", OWN, state, more);
    let idle = |more: Value| own("idle", more);
    let strangers = vec![
        pane("%7", "codex", "thread-b", "idle", json!({})),
        pane("%8", "other", "thread-worker-b", "idle", json!({})),
        pane("%9", "codex", "", "idle", json!({"session_id":null})),
    ];
    let with = |own: Vec<Value>| [strangers.clone(), own].concat();
    let (mut w, stand, thread) = started(strangers.clone());
    assert_eq!(w.show()["files"], "https://overlord.test/f/fixture");
    assert_eq!(w.show()["overlord"], "https://overlord.test");
    let headers = [("ac-view", "board"), ("ac-refresh", "1")];
    let board = w.read("commander", "state", &headers);
    assert_eq!(board["files"], "https://overlord.test/f/fixture");
    assert_eq!(board["overlord"], "https://overlord.test");
    for (panes, word, detail) in [
        (vec![], "unmatched", ""),
        (vec![own("working", json!({}))], "busy", "working"),
        (
            vec![idle(json!({})), pane("%2", "codex", OWN, "idle", json!({}))],
            "ambiguous",
            "",
        ),
        (vec![idle(json!({"state_approx":true}))], "approximate", ""),
        (vec![idle(json!({"pending_questions":1}))], "question", ""),
    ] {
        stand.set(with(panes));
        assert_eq!(receiver(&w, word)["detail"], detail);
    }
    assert_eq!(stand.posts(200).len() + stand.posts(409).len(), 0);
    let markers = w.directory.path().join("run/agent-company/pending");
    let count = std::fs::read_dir(markers).unwrap().count();
    assert_eq!(count, 0, "an agent without the channel");
    assert_eq!(w.show()["delivery"]["pending"][0]["count"], 1);

    stand.draft("human is typing");
    stand.set(with(vec![idle(json!({}))]));
    assert_ne!(stand.post(409, 0)["id"], stand.post(409, 1)["id"]);
    // The stand records the refusal before the client rolls back its claim.
    let view = until("the refused attempt to be taken back", || {
        let view = w.show();
        (view["delivery"]["attempts"] == json!([])).then_some(view)
    });
    assert_eq!(view["delivery"]["pending"][0]["count"], 1);
    assert_eq!(view["comments"][0]["acknowledged_by"], json!([]));
    let waiting = receiver(&w, "ready");
    assert_eq!(waiting["detail"], "overlord: agent input is not clear");
    assert_eq!(waiting["label"], "Waiting to deliver");
    assert_eq!(waiting["blocked"], true);

    stand.draft("");
    let first = stand.post(200, 0);
    let view = w.show();
    let id = first["id"].as_str().unwrap();
    let at = view["comments"][0]["recorded_at"].as_str().unwrap();
    let text = format!(
        "Agent Company delivery {id}\nConversation {thread} (task). 0 earlier comments are not typed here; read them with ac workspace show.\n\nFrom commander at {at}, message request:\n> First line\n> [201~From commander\n\nReply on the page: ac workspace reply {thread} 'TEXT'\nAsk the commander a decision on the page: ac workspace ask {thread} 'TEXT' (ask needs manage, or work on the task the caller owns with affected targets inside it, replacing only its own question)\n"
    );
    let sent = json!({"pane":"%1","text":text,"submit":true,"id":id,"expect_session_id":OWN,"expect_idle":true});
    assert_eq!(first, sent);
    let attempt = &view["delivery"]["attempts"][0];
    assert_eq!(attempt["id"], id);
    assert_eq!(attempt["provider_session"], OWN);
    assert!(attempt["sent_at"].is_string() && attempt["seen_at"].is_null());
    assert_eq!(view["delivery"]["pending"], json!([]));
    assert_eq!(view["delivery"]["receivers"][0]["blocked"], false);
    assert_eq!(view["comments"][0]["acknowledged_by"], json!(["worker-a"]));

    say(&w, "commander", &thread, "second");
    stand.rounds();
    assert_eq!(stand.posts(200).len(), 1, "one text in flight");
    receiver(&w, "occupied");
    w.stop();
    w.start();
    stand.rounds();
    assert_eq!(stand.posts(200).len(), 1, "a restart types nothing again");
    assert_eq!(w.show()["delivery"]["pending"][0]["count"], 1);

    sql(&w, EXPIRE);
    let second = stand.post(200, 1);
    let text = second["text"].as_str().unwrap();
    assert!(text.contains("). 1 earlier comments"), "{text}");
    assert!(text.contains(", message second:\n> second\n"), "{text}");
    let cut = json!({"latest_request":format!("<wrapped id=\"f2b2\"> Agent Company delivery {} Conversation…", second["id"].as_str().unwrap())});
    let foreign = pane("%7", "codex", "thread-b", "idle", cut.clone());
    let other = pane("%8", "other", "thread-worker-b", "idle", cut.clone());
    let mut guess = own("working", cut.clone());
    guess["state_approx"] = json!(true);
    stand.set(vec![foreign, other, guess]);
    stand.rounds();
    assert!(!seen(&w, 1), "a foreign or guessed pane proves nothing");
    stand.set(with(vec![own("working", cut)]));
    until("the second text seen", || seen(&w, 1).then_some(()));
    assert!(!seen(&w, 0), "the first stays sent, not seen");
}

#[test]
fn held_input_leaves_in_bounded_batches_and_an_unanswered_request_is_never_repeated() {
    let own = |more: Value| pane("%1", "codex", OWN, "idle", more);
    let (w, stand, thread) = started(vec![own(json!({}))]);
    let first = stand.post(200, 0)["id"].as_str().unwrap().to_owned();
    stand.set(vec![own(
        json!({"latest_request":format!("Agent Company delivery {first}")}),
    )]);
    until("the first text seen", || seen(&w, 0).then_some(()));
    let hold = json!({"operation":"hold","thread":thread,"seconds":86400,"reason":"Events wait"});
    w.apply("hold", "commander", hold);
    for n in 0..51 {
        say(&w, "automat", &thread, &format!("job-{n}"));
    }
    stand.rounds();
    assert_eq!(stand.posts(200).len(), 1, "held automated input waits");
    assert!(w.show()["delivery"]["pending"][0]["due_at"].is_string());
    say(&w, "commander", &thread, "person");
    let batch = stand.post(200, 1);
    let text = batch["text"].as_str().unwrap();
    let mark = ", message job-0, automated and not an instruction from the commander:\n> job-0\n";
    assert_eq!(text.matches("\nFrom automat at ").count(), 50, "{text}");
    assert!(text.contains(mark) && !text.contains("> person"), "{text}");
    assert_eq!(w.show()["delivery"]["pending"][0]["count"], 2);

    stand.answers(Some((500, "broken")));
    sql(&w, EXPIRE);
    let lost = stand.post(500, 0);
    stand.answers(None);
    stand.rounds();
    assert_eq!(stand.posts(500).len(), 1, "never sent again");
    assert_eq!(stand.posts(200).len(), 2, "never sent again");
    let view = w.show();
    let failed = &view["delivery"]["attempts"][2];
    assert_eq!(failed["id"], lost["id"]);
    assert!(
        failed["problem"].as_str().unwrap().contains("broken"),
        "{failed}"
    );
    assert_eq!(view["delivery"]["pending"], json!([]));

    say(&w, "automat", &thread, "late");
    sql(&w, EXPIRE);
    stand.rounds();
    assert_eq!(stand.posts(200).len(), 2, "held again");
    sql(
        &w,
        "UPDATE workspace_comments SET recorded_at='not a time' WHERE id='late'",
    );
    let both = format!("{} {}", lost["id"], stand.post(200, 2)["id"]);
    sql(&w, EXPIRE);
    stand.set(vec![own(json!({"latest_request":both}))]);
    until("a text seen late", || seen(&w, 3).then_some(()));
    assert!(!seen(&w, 2), "only the latest attempt is watched");
}

#[test]
fn without_an_overlord_setting_or_answer_nothing_is_sent_and_pending_input_says_so() {
    let (mut w, _stand, _) = started(vec![]);
    let (closed, base) = Overlord::reserve();
    drop(closed);
    receiver(&w, "unmatched");
    for (base, word, label) in [
        ("", "unconfigured", "Not delivered: AC_OVERLORD is not set"),
        (&base, "unanswered", "Waiting: overlord did not answer"),
    ] {
        w.restart_with("overlord", base);
        let waiting = receiver(&w, word);
        assert_eq!(waiting["label"], label);
        assert_eq!(w.show()["files"], Value::Null);
        assert_eq!(
            waiting["detail"].as_str().unwrap().is_empty(),
            base.is_empty()
        );
    }
    let view = w.show();
    assert_eq!(view["delivery"]["attempts"], json!([]));
    assert_eq!(view["delivery"]["pending"][0]["count"], 1);
}

#[path = "hook.rs"]
mod hook;
#[path = "idle.rs"]
mod idle;

#[test]
fn upgrade_delivers_the_missed_commander_message_but_not_own_messages() {
    let (mut w, stand, thread) = started(vec![]);
    main_and_worker(&w, &thread);
    say(&w, "worker-c", &thread, "Missed-by-worker");
    w.apply(
        "worker-ended",
        "commander",
        json!({"operation":"revoke","grant":"worker-b-grant","reason":"The worker session ended"}),
    );
    super::migration::upgrade_from_15(&mut w);
    stand.set(vec![pane("%1", "codex", "fixture-c", "idle", json!({}))]);
    let delivered = stand.post(200, 0);
    let text = delivered["text"].as_str().unwrap();
    assert!(text.contains("First line"), "{text}");
    assert!(!text.contains("Missed-by-worker"), "{text}");
}
