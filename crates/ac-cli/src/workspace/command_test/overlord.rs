use crate::server::Workspace;
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[path = "../../../../../vendor/overlord/src/daemon/input/refusal.rs"]
#[rustfmt::skip]
pub(crate) mod refusal;

const NOT_CLEAR: &str = "agent does not report whether its input is clear";

#[derive(Default)]
pub(crate) struct Stand {
    panes: Vec<Value>,
    pub(crate) old_empty: Option<Instant>,
    peers: Vec<Value>,
    base: String,
    then: Option<Vec<Value>>,
    answer: Option<(u16, &'static str)>,
    lost: Option<Value>,
    held: bool,
    waiting: usize,
    pub(crate) observations: usize,
    draft: String,
    screen: String,
    on_create: Option<Box<dyn FnOnce() + Send>>,
    quota: Option<Box<dyn Fn() -> Option<Value> + Send>>,
    extensions: Vec<Value>,
    source: Value,
    pub(crate) posts: Vec<(bool, u16, Value)>,
}

impl Stand {
    fn quota_reply(&self) -> Option<Value> {
        if let Some(feed) = &self.quota {
            return feed();
        }
        let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
        let account = |provider: &str| serde_json::json!({"id":format!("{provider}:1a40d318853e04e906f7"),"provider":provider,"updated_at":now,"windows":[{"remaining":75}]});
        Some(serde_json::json!({"accounts":[account("codex"),account("claude")]}))
    }
}

#[derive(Clone)]
pub(crate) struct Overlord(pub(crate) Arc<Mutex<Stand>>);

impl Overlord {
    pub(crate) fn start(w: &Workspace, panes: Vec<Value>) -> Self {
        let (listener, base, stand) = Self::unreachable(panes);
        std::fs::write(w.directory.path().join("overlord"), &base).unwrap();
        stand.extensions(vec![json!({"id":"codex","kind":"agent","builtin":true,"enabled":true,"missing_requires":[]})]);
        Self::run(listener, stand.clone());
        stand
    }
    /// A listener and its address, before the stand-in serves anything (a down host).
    pub(crate) fn reserve() -> (TcpListener, String) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        (listener, base)
    }
    /// Start serving on a reserved listener: the same host reconnecting.
    pub(crate) fn run(listener: TcpListener, stand: Self) {
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                stand.answer(stream.unwrap());
            }
        });
    }
    pub(crate) fn unreachable(panes: Vec<Value>) -> (TcpListener, String, Self) {
        let (listener, base) = Self::reserve();
        let stand = Self(Arc::default());
        stand.0.lock().unwrap().base = base.clone();
        stand.set(panes);
        (listener, base, stand)
    }
    pub(crate) fn set_peers(&self, peers: Vec<Value>) {
        self.0.lock().unwrap().peers = peers;
    }
    pub(crate) fn answer(&self, mut stream: std::net::TcpStream) {
        let Some((head, request)) = whole_request(&mut stream) else {
            return;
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
            let panes = match stand.old_empty.map(|t| t.elapsed()) {
                Some(age) if age < Duration::from_millis(800) => vec![],
                Some(age) if age < Duration::from_secs(3) => vec![pane(
                    "%1",
                    "codex",
                    "older-session",
                    "idle",
                    json!({"state_approx":true}),
                )],
                _ => stand.panes.clone(),
            };
            let mut listed = json!({"host":"fixture","now":0,"sessions":panes});
            if !stand.source.is_null() {
                listed["source"] = stand.source.clone();
            }
            if let Some(next) = stand.then.take() {
                stand.panes = next;
            }
            (200, listed)
        } else if head.starts_with("get /api/screen?") {
            (200, json!({"text":stand.screen,"cursor":{"x":2,"y":1}}))
        } else if head.starts_with("get /api/capabilities ") {
            (
                200,
                json!({"extensions":stand.extensions,"delivery":["claude","codex","muse","opencode"],"delivery_model":stand.extensions.iter().any(|e| e["id"] == "opencode" && e["enabled"] == true),"delivery_restore_model":stand.extensions.iter().any(|e| e["id"] == "opencode" && e["enabled"] == true)}),
            )
        } else if head.starts_with("get /api/quotas ") {
            let Some(snapshot) = stand.quota_reply() else {
                return;
            };
            (200, snapshot)
        } else if head.starts_with("get /api/peers ") {
            (200, json!({"self":"fixture","peers":stand.peers}))
        } else if head.starts_with("post /api/terminal-create ") {
            let sent: Value = serde_json::from_slice(&request).unwrap();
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
            if let Some(change) = stand.on_create.take() {
                change();
            }
            let record = ["tree/", ""].into_iter().find_map(|prefix| {
                std::fs::read_to_string(format!("{root}/{prefix}.worker/.ac/worker.json")).ok()
            });
            let created = json!({"sent":sent,"record":record});
            stand.posts.push((true, 201, created));
            (200, json!({"pane":"%5"}))
        } else {
            assert!(head.starts_with("post /api/keys "), "{head}");
            let marked = head.contains("\r\nx-overlord: ") && !head.contains("\r\norigin: ");
            let sent: Value = serde_json::from_slice(&request).unwrap();
            let (status, error) = if !stand.draft.is_empty() && sent["expect_idle"] == true {
                (
                    409,
                    [refusal::INPUT_NOT_CLEAR, NOT_CLEAR][usize::from(stand.draft == "u")],
                )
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
    pub(crate) fn screen(&self, value: &str) {
        self.0.lock().unwrap().screen = value.to_owned();
    }
    pub(crate) fn set(&self, panes: Vec<Value>) {
        self.0.lock().unwrap().panes = panes;
    }
    pub(crate) fn extensions(&self, extensions: Vec<Value>) {
        self.0.lock().unwrap().extensions = extensions;
    }
    pub(crate) fn source(&self, source: Value) {
        self.0.lock().unwrap().source = source;
    }
    pub(crate) fn then(&self, panes: Vec<Value>) {
        self.0.lock().unwrap().then = Some(panes);
    }
    pub(crate) fn answers(&self, answer: Option<(u16, &'static str)>) {
        self.0.lock().unwrap().answer = answer;
    }
    pub(crate) fn draft(&self, value: &str) {
        self.0.lock().unwrap().draft = value.to_owned();
    }
    pub(crate) fn holds(&self, held: bool) {
        self.0.lock().unwrap().held = held;
    }
    pub(crate) fn asked(&self) {
        until("a request in flight", || {
            (self.0.lock().unwrap().waiting > 0).then_some(())
        });
    }
    pub(crate) fn posts(&self, status: u16) -> Vec<Value> {
        let posts = &self.0.lock().unwrap().posts;
        assert!(posts.iter().all(|post| post.0), "every request is marked");
        let chosen = posts.iter().filter(|post| post.1 == status);
        chosen.map(|post| post.2.clone()).collect()
    }
    pub(crate) fn post(&self, status: u16, index: usize) -> Value {
        until("a request", || self.posts(status).into_iter().nth(index))
    }
    pub(crate) fn rounds(&self) {
        let seen = self.0.lock().unwrap().observations;
        until("two more observations", || {
            (self.0.lock().unwrap().observations >= seen + 2).then_some(())
        });
    }

    pub(crate) fn base(&self) -> String {
        self.0.lock().unwrap().base.clone()
    }
    pub(crate) fn requested_window(&self) -> bool {
        let stand = self.0.lock().unwrap();
        stand.lost.is_some() || stand.posts.iter().any(|post| post.1 == 201)
    }
    pub(crate) fn on_create(&self, change: impl FnOnce() + Send + 'static) {
        self.0.lock().unwrap().on_create = Some(Box::new(change));
    }
    pub(crate) fn quota_feed(&self, feed: impl Fn() -> Option<Value> + Send + 'static) {
        self.0.lock().unwrap().quota = Some(Box::new(feed));
    }
    pub(crate) fn quotas(&self, snapshot: Value) {
        self.quota_feed(move || Some(snapshot.clone()));
    }
}

pub(crate) fn pane(id: &str, agent: &str, session: &str, state: &str, more: Value) -> Value {
    let mut pane = json!({"pane":id,"agent":agent,"state":state,"state_approx":false,"pending_questions":0,"session_id":session,"latest_request":null,"pid":1});
    for (key, value) in more.as_object().into_iter().flatten() {
        pane[key] = value.clone();
    }
    pane
}

pub(crate) fn whole_request(stream: &mut impl Read) -> Option<(String, Vec<u8>)> {
    let (mut head, mut byte) = (Vec::new(), [0u8]);
    while !head.ends_with(b"\r\n\r\n") {
        stream.read_exact(&mut byte).ok()?;
        head.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&head).to_ascii_lowercase();
    let length = head
        .lines()
        .find_map(|line| line.strip_prefix("content-length:")?.trim().parse().ok())
        .unwrap_or(0);
    let mut body = vec![0; length];
    stream.read_exact(&mut body).ok()?;
    Some((head, body))
}

pub(crate) fn until<T>(what: &str, mut ready: impl FnMut() -> Option<T>) -> T {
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
