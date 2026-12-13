use super::Workspace;
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::TcpListener,
    process::Command,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[path="amend.rs"] #[rustfmt::skip] mod amend;
#[path="delivery_noise.rs"] #[rustfmt::skip] mod delivery_noise;
#[path="delivery_notices.rs"] #[rustfmt::skip] mod delivery_notices;
#[path="delivery_relief.rs"] #[rustfmt::skip] mod delivery_relief;
#[path="nudge.rs"] #[rustfmt::skip] mod nudge;
#[path="worker.rs"] #[rustfmt::skip] mod worker;
#[path="worker_alert.rs"] #[rustfmt::skip] mod worker_alert;

#[derive(Default)]
struct Stand {
    panes: Vec<Value>,
    peers: Vec<Value>,
    base: String,
    then: Option<Vec<Value>>,
    answer: Option<(u16, &'static str)>,
    lost: Option<Value>,
    held: bool,
    waiting: usize,
    observations: usize,
    draft: String,
    screen: String,
    quota_exhausted: bool,
    quota: Option<Value>,
    extensions: Vec<Value>,
    posts: Vec<(bool, u16, Value)>,
}

#[derive(Clone)]
pub(super) struct Overlord(Arc<Mutex<Stand>>);

impl Overlord {
    pub(super) fn start(w: &Workspace, panes: Vec<Value>) -> Self {
        let (listener, base) = Self::reserve();
        std::fs::write(w.directory.path().join("overlord"), &base).unwrap();
        let stand = Self(Arc::default());
        stand.0.lock().unwrap().base = base;
        stand.extensions(vec![json!({"id":"codex","kind":"agent","builtin":true,"enabled":true,"missing_requires":[]})]);
        stand.set(panes);
        Self::run(listener, stand.clone());
        stand
    }
    /// A listener and its address, before the stand-in serves anything (a down host).
    fn reserve() -> (TcpListener, String) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        (listener, base)
    }
    /// Start serving on a reserved listener: the same host reconnecting.
    fn run(listener: TcpListener, stand: Self) {
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                stand.answer(stream.unwrap());
            }
        });
    }
    pub(super) fn unreachable(panes: Vec<Value>) -> (TcpListener, String, Self) {
        let (listener, base) = Self::reserve();
        let stand = Self(Arc::default());
        stand.0.lock().unwrap().base = base.clone();
        stand.set(panes);
        (listener, base, stand)
    }
    pub(super) fn set_peers(&self, peers: Vec<Value>) {
        self.0.lock().unwrap().peers = peers;
    }
    fn answer(&self, mut stream: std::net::TcpStream) {
        let (mut request, mut chunk) = (Vec::new(), [0u8; 4096]);
        let complete = |request: &[u8]| {
            let text = String::from_utf8_lossy(request).to_ascii_lowercase();
            let head = text.find("\r\n\r\n")? + 4;
            let length = text.split("content-length: ").nth(1);
            let length = length.map_or(0, |rest| rest.lines().next().unwrap().parse().unwrap());
            (request.len() >= head + length).then(|| (text[..head].to_owned(), head))
        };
        let (head, body) = loop {
            let read = match stream.read(&mut chunk) {
                Ok(read) => read,
                Err(_) => return,
            };
            if read == 0 {
                return;
            }
            request.extend_from_slice(&chunk[..read]);
            if let Some(found) = complete(&request) {
                break found;
            }
        };
        if head.starts_with("post /api/keys ") {
            self.0.lock().unwrap().waiting += 1;
            until("the answer to be let go", || {
                (!self.0.lock().unwrap().held).then_some(())
            });
        }
        let mut stand = self.0.lock().unwrap();
        let (status, answer) = if head.starts_with("get /api/sessions?watcher=1 ") {
            stand.observations += 1;
            let listed = json!({"host":"fixture","now":0,"sessions":stand.panes});
            if let Some(next) = stand.then.take() {
                stand.panes = next;
            }
            (200, listed)
        } else if head.starts_with("get /api/screen?") {
            (200, json!({"text":stand.screen,"cursor":{"x":2,"y":1}}))
        } else if head.starts_with("get /api/capabilities ") {
            (200, json!({"extensions":stand.extensions}))
        } else if head.starts_with("get /api/quotas ") {
            let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
            (200, stand.quota.clone().unwrap_or_else(|| json!({"accounts":[{"id":"codex:1a40d318853e04e906f7","provider":"codex","updated_at":now,"windows":[{"remaining":if stand.quota_exhausted { 0 } else { 75 }}]}]})))
        } else if head.starts_with("get /api/peers ") {
            (200, json!({"self":"fixture","peers":stand.peers}))
        } else if head.starts_with("post /api/terminal-create ") {
            let sent: Value = serde_json::from_slice(&request[body..]).unwrap();
            let asked_again = stand.lost.as_ref() == Some(&sent);
            let failure = match sent["target"].as_str().unwrap() {
                "bad" => Some(409),
                "uncertain" => Some(500),
                "lost" if !asked_again => Some(500),
                _ => None,
            };
            if let Some(status) = failure {
                stand.lost = Some(sent);
                write!(
                    stream,
                    "HTTP/1.1 {status} X\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{{}}"
                )
                .unwrap();
                return;
            }
            let root = sent["cwd"].as_str().unwrap();
            let record = [
                format!("{root}/tree/.worker/.ac/worker.json"),
                format!("{root}/.worker/.ac/worker.json"),
            ]
            .into_iter()
            .find_map(|path| std::fs::read_to_string(path).ok());
            stand
                .posts
                .push((true, 201, json!({"sent":sent,"record":record})));
            (200, json!({"pane":"%5"}))
        } else {
            assert!(head.starts_with("post /api/keys "), "{head}");
            let marked = head.contains("\r\nx-overlord: ") && !head.contains("\r\norigin: ");
            let sent: Value = serde_json::from_slice(&request[body..]).unwrap();
            let (status, error) = if !stand.draft.is_empty() && sent["expect_idle"] == true {
                (409, "input box is not empty")
            } else {
                stand.answer.unwrap_or((200, ""))
            };
            stand.posts.push((marked, status, sent));
            (status, json!({"ok":status == 200,"error":error}))
        };
        let answer = answer.to_string();
        let _ = write!(
            stream,
            "HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{answer}",
            answer.len()
        );
    }
    pub(super) fn screen(&self, value: &str) {
        self.0.lock().unwrap().screen = value.to_owned();
    }
    pub(super) fn set(&self, panes: Vec<Value>) {
        self.0.lock().unwrap().panes = panes;
    }
    pub(super) fn quota_exhausted(&self, exhausted: bool) {
        self.0.lock().unwrap().quota_exhausted = exhausted;
    }
    pub(super) fn quotas(&self, snapshot: Value) {
        self.0.lock().unwrap().quota = Some(snapshot);
    }
    pub(super) fn extensions(&self, extensions: Vec<Value>) {
        self.0.lock().unwrap().extensions = extensions;
    }
    fn then(&self, panes: Vec<Value>) {
        self.0.lock().unwrap().then = Some(panes);
    }
    fn answers(&self, answer: Option<(u16, &'static str)>) {
        self.0.lock().unwrap().answer = answer;
    }
    fn draft(&self, value: &str) {
        self.0.lock().unwrap().draft = value.to_owned();
    }
    fn holds(&self, held: bool) {
        self.0.lock().unwrap().held = held;
    }
    fn asked(&self) {
        until("a request in flight", || {
            (self.0.lock().unwrap().waiting > 0).then_some(())
        });
    }
    pub(super) fn posts(&self, status: u16) -> Vec<Value> {
        let posts = &self.0.lock().unwrap().posts;
        assert!(posts.iter().all(|post| post.0), "every request is marked");
        let chosen = posts.iter().filter(|post| post.1 == status);
        chosen.map(|post| post.2.clone()).collect()
    }
    fn post(&self, status: u16, index: usize) -> Value {
        until("a request", || self.posts(status).into_iter().nth(index))
    }
    fn rounds(&self) {
        let seen = self.0.lock().unwrap().observations;
        until("two more observations", || {
            (self.0.lock().unwrap().observations >= seen + 2).then_some(())
        });
    }
}

pub(super) fn pane(id: &str, agent: &str, session: &str, state: &str, more: Value) -> Value {
    let mut pane = json!({"pane":id,"agent":agent,"state":state,"state_approx":false,"pending_questions":0,"session_id":session,"latest_request":null,"pid":1});
    for (key, value) in more.as_object().into_iter().flatten() {
        pane[key] = value.clone();
    }
    pane
}

pub(super) fn until<T>(what: &str, mut ready: impl FnMut() -> Option<T>) -> T {
    // The wait itself is on an observed event; this cap is only a watchdog for CI load.
    let end = Instant::now() + Duration::from_secs(120);
    loop {
        if let Some(found) = ready() {
            return found;
        }
        assert!(Instant::now() < end, "Timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[path = "worker_helpers.rs"]
pub(super) mod worker_helpers;

fn receiver(w: &Workspace, word: &str) -> Value {
    until(word, || {
        let receivers = w.show()["delivery"]["receivers"].clone();
        let mut all = receivers.as_array().unwrap().iter();
        all.find(|r| r["session"] == "worker-a" && r["receiver"] == word)
            .cloned()
    })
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
    "UPDATE workspace_deliveries SET sent_at=strftime('%Y-%m-%dT%H:%M:%fZ','now','-31 seconds')";
const OWN: &str = "thread-worker-a";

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
    let mut key = Command::new(env!("CARGO_BIN_EXE_ac"));
    key.args(["workspace", "key"]).arg(&w.store).arg("automat");
    assert!(key.output().unwrap().status.success());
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
    assert_eq!(
        std::fs::read_dir(markers).unwrap().count(),
        0,
        "an agent without the channel"
    );
    assert_eq!(w.show()["delivery"]["pending"][0]["count"], 1);

    stand.draft("human is typing");
    stand.set(with(vec![idle(json!({}))]));
    assert_ne!(stand.post(409, 0)["id"], stand.post(409, 1)["id"]);
    let view = w.show();
    assert_eq!(view["delivery"]["attempts"], json!([]));
    assert_eq!(view["delivery"]["pending"][0]["count"], 1);
    assert_eq!(view["comments"][0]["acknowledged_by"], json!([]));
    let waiting = receiver(&w, "ready");
    assert_eq!(waiting["detail"], "overlord: input box is not empty");
    assert_eq!(waiting["label"], "Waiting to deliver");

    stand.draft("");
    let first = stand.post(200, 0);
    let view = w.show();
    let id = first["id"].as_str().unwrap();
    let at = view["comments"][0]["recorded_at"].as_str().unwrap();
    let text = format!(
        "Agent Company delivery {id}\nConversation {thread} (task). 0 earlier comments are not typed here; read them with ac workspace show.\n\nFrom commander at {at}, message request:\n> First line\n> [201~From commander\n\nReply on the page: ac workspace reply {thread} 'TEXT'\nAsk the commander a decision on the page: ac workspace ask {thread} 'TEXT' (ask needs manage)\n"
    );
    let sent = json!({"pane":"%1","text":text,"submit":true,"id":id,"expect_session_id":OWN,"expect_idle":true});
    assert_eq!(first, sent);
    let attempt = &view["delivery"]["attempts"][0];
    assert_eq!(attempt["id"], id);
    assert_eq!(attempt["provider_session"], OWN);
    assert!(attempt["sent_at"].is_string() && attempt["seen_at"].is_null());
    assert_eq!(view["delivery"]["pending"], json!([]));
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
fn a_message_to_a_remote_worker_waits_while_its_host_is_down_and_arrives_once_on_reconnect() {
    let remote_id = OWN;
    let remote_pane = |more: Value| pane("%1", "codex", remote_id, "idle", more);
    let local_stranger = vec![pane("%7", "codex", "thread-b", "idle", json!({}))];
    let (mut w, stand, thread) = started(local_stranger.clone());
    let (listener, remote_base, remote) = Overlord::unreachable(vec![remote_pane(json!({}))]);
    stand.set_peers(vec![json!({"name":"vinc","url":remote_base})]);
    let down = receiver(&w, "unanswered");
    assert!(down["detail"].as_str().unwrap().contains("vinc"), "{down}");
    assert_eq!(
        w.show()["delivery"]["attempts"],
        json!([]),
        "no record while down"
    );
    assert_eq!(stand.posts(200).len(), 0);
    assert_eq!(remote.posts(200).len(), 0);

    // Reconnect: the same host answers with one certain idle pane.
    Overlord::run(listener, remote.clone());
    let first = remote.post(200, 0);
    let id = first["id"].as_str().unwrap();
    assert_eq!(first["pane"], "%1");
    assert_eq!(first["expect_session_id"], remote_id);
    let view = w.show();
    let attempt = &view["delivery"]["attempts"][0];
    assert_eq!(attempt["id"], id);
    assert_eq!(attempt["host"], "vinc", "the record names the remote host");
    assert!(attempt["seen_at"].is_null());
    assert_eq!(stand.posts(200).len(), 0, "nothing typed locally");

    // The remote shows the id: seen.
    remote.set(vec![remote_pane(
        json!({"latest_request":format!("Agent Company delivery {id}")}),
    )]);
    until("the remote text seen", || seen(&w, 0).then_some(()));

    // The same provider session on both hosts reads ambiguous and gets no post.
    stand.set(vec![
        pane("%7", "codex", "thread-b", "idle", json!({})),
        pane("%1", "codex", remote_id, "idle", json!({})),
    ]);
    say(&w, "commander", &thread, "later");
    receiver(&w, "ambiguous");
    remote.rounds();
    stand.rounds();
    assert_eq!(remote.posts(200).len(), 1, "ambiguous sends nothing");
    assert_eq!(stand.posts(200).len(), 0, "ambiguous sends nothing");
    assert_eq!(
        w.show()["delivery"]["attempts"].as_array().unwrap().len(),
        1
    );

    // Clear the local holder: the pending message arrives once on the remote,
    // and a restart types nothing again.
    stand.set(local_stranger);
    let second = remote.post(200, 1);
    assert_ne!(second["id"].as_str().unwrap(), id);
    assert_eq!(w.show()["delivery"]["attempts"][1]["host"], "vinc");
    w.stop();
    w.start();
    remote.rounds();
    assert_eq!(
        remote.posts(200).len(),
        2,
        "one post per message, no duplicate"
    );
    assert_eq!(stand.posts(200).len(), 0);
    assert_eq!(
        w.show()["delivery"]["attempts"].as_array().unwrap().len(),
        2
    );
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
    assert!(
        !seen(&w, 2),
        "only the latest attempt of a session is watched"
    );
}

#[test]
fn without_an_overlord_setting_or_answer_nothing_is_sent_and_pending_input_says_so() {
    let (mut w, _stand, _) = started(vec![]);
    let setting = w.directory.path().join("overlord");
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", closed.local_addr().unwrap());
    drop(closed);
    receiver(&w, "unmatched");
    for (base, word, label) in [
        ("", "unconfigured", "Not delivered: AC_OVERLORD is not set"),
        (&base, "unanswered", "Waiting: overlord did not answer"),
    ] {
        w.stop();
        std::fs::write(&setting, base).unwrap();
        w.start();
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
    w.apply("register-b", "commander", json!({"operation":"register","session":"worker-b","engine":"codex","provider_session":"fixture-b","label":"worker-b"}));
    for id in ["worker-a", "worker-b"] {
        assert!(
            Command::new(env!("CARGO_BIN_EXE_ac"))
                .args(["workspace", "key"])
                .arg(&w.store)
                .arg(id)
                .output()
                .unwrap()
                .status
                .success()
        );
    }
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("main-duty", "commander", json!({"operation":"commission","role":"main","sessions":["worker-a"],"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source,"reason":"Main handles returned work"}));
    w.apply("main-binding", "worker-a", json!({"operation":"bind","commission":"main-duty","generation":0,"session":"worker-a","reason":"Main is active","evidence":[{"reference":"fixture","observation":"Main is registered"}]}));
    w.apply("worker-b-grant", "commander", json!({"operation":"grant","session":"worker-b","scope":{"kind":"target","key":format!("task:{thread}")},"capabilities":["work"],"source":source,"reason":"Started as a worker for this task"}));
    let t = w.show()["threads"][0].clone();
    w.apply("assign-b", "worker-a", json!({"operation":"assign","thread":thread,"generation":t["generation"],"expected":t["basis"]["task"]["expected"],"session":"worker-b","reason":"Worker starts"}));
    w.apply(
        "already-seen",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":"Already seen by worker"}),
    );
    w.apply(
        "missed",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":"Missed by worker"}),
    );
    let view = w.show();
    let read = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "already-seen")
        .unwrap();
    w.apply("worker-read", "worker-b", json!({"operation":"acknowledge","thread":thread,"comment":read["id"],"digest":read["source"]["snapshot"]}));
    w.apply(
        "worker-ended",
        "commander",
        json!({"operation":"revoke","grant":"worker-b-grant","reason":"The worker session ended"}),
    );
    super::migration::upgrade_from_15(&mut w);
    stand.set(vec![pane("%1", "codex", OWN, "idle", json!({}))]);
    let delivered = stand.post(200, 0);
    let text = delivered["text"].as_str().unwrap();
    assert!(text.contains("First line"), "{text}");
    assert!(!text.contains("Missed by worker"), "{text}");
    assert!(!text.contains("Already seen by worker"), "{text}");
}

#[test]
fn terminals_list_every_overlord_host_and_a_silent_one_holds_back_no_other() {
    let mut w = Workspace::empty();
    let far = Overlord::start(&w, vec![pane("%1", "claude", "there", "idle", json!({}))]);
    let stand = Overlord::start(&w, vec![pane("%1", "codex", "here", "idle", json!({}))]);
    w.start();
    // Two peers that accept the connection and never answer: each costs its own timeout.
    let silent: Vec<_> = (0..2).map(|_| Overlord::reserve()).collect();
    let mut peers = vec![
        json!({"name":"fixture","url":"http://127.0.0.1:9"}),
        json!({"name":"far","url":far.0.lock().unwrap().base}),
    ];
    peers.extend(
        silent
            .iter()
            .enumerate()
            .map(|(i, (_, url))| json!({"name":format!("silent{i}"),"url":url})),
    );
    stand.set_peers(peers);
    let commander = std::fs::read_to_string(w.credential("commander")).unwrap();
    let begun = Instant::now();
    let answer: Value = ureq::get(format!("{}/api/sidebar", w.endpoint))
        .header("Authorization", format!("Bearer {commander}"))
        .call()
        .unwrap()
        .body_mut()
        .read_json()
        .unwrap();
    let took = begun.elapsed();
    let hosts = answer["hosts"].as_array().unwrap();
    let names: Vec<_> = hosts.iter().map(|h| h["name"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        ["fixture", "far", "silent0", "silent1"],
        "own host first, itself never twice"
    );
    for (host, agent) in [(&hosts[0], "codex"), (&hosts[1], "claude")] {
        assert_eq!(host["sessions"][0]["pane"], "%1", "{answer}");
        assert_eq!(host["sessions"][0]["agent"], agent, "{answer}");
    }
    assert_eq!(hosts[2]["sessions"], Value::Null, "unknown, not empty");
    assert_eq!(hosts[3]["sessions"], Value::Null, "unknown, not empty");
    assert!(
        took < Duration::from_millis(3500),
        "silent hosts are read side by side: {took:?}"
    );
    for (listener, _) in &silent {
        let (mut peer, _) = listener.accept().unwrap();
        let mut head = [0u8; 2048];
        let read = peer.read(&mut head).unwrap();
        let head = String::from_utf8_lossy(&head[..read]).to_ascii_lowercase();
        assert!(head.starts_with("get /api/sessions?watcher=1 "), "{head}");
        assert!(
            !head.contains("authorization") && !head.contains(commander.trim()),
            "{head}"
        );
    }
}
