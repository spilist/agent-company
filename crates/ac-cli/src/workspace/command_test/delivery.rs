use super::Workspace;
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::TcpListener,
    process::Command,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[derive(Default)]
struct Stand {
    panes: Vec<Value>,
    refusal: Option<(u16, &'static str)>,
    observations: usize,
    posts: Vec<(bool, u16, Value)>,
}

fn overlord(w: &Workspace) -> Arc<Mutex<Stand>> {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::fs::write(w.directory.path().join("overlord"), base).unwrap();
    let stand = Arc::new(Mutex::new(Stand::default()));
    let shared = stand.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut request = Vec::new();
            let mut chunk = [0u8; 4096];
            let (head, length) = loop {
                let read = stream.read(&mut chunk).unwrap();
                request.extend_from_slice(&chunk[..read]);
                let text = String::from_utf8_lossy(&request).to_ascii_lowercase();
                if let Some(end) = text.find("\r\n\r\n") {
                    let length = text[..end]
                        .lines()
                        .find_map(|line| line.strip_prefix("content-length: "))
                        .map_or(0, |value| value.trim().parse::<usize>().unwrap());
                    break (end + 4, length);
                }
                assert!(read > 0, "request ended inside its head");
            };
            while request.len() < head + length {
                let read = stream.read(&mut chunk).unwrap();
                request.extend_from_slice(&chunk[..read]);
            }
            let lower = String::from_utf8_lossy(&request[..head]).to_ascii_lowercase();
            let mut stand = shared.lock().unwrap();
            let (status, body) = if lower.starts_with("get /api/sessions?watcher=1 ") {
                stand.observations += 1;
                (
                    200,
                    json!({"host":"fixture","now":0,"sessions":stand.panes}),
                )
            } else {
                assert!(lower.starts_with("post /api/keys "), "{lower}");
                let marked = lower.contains("\r\nx-overlord: ") && !lower.contains("\r\norigin: ");
                let sent = serde_json::from_slice(&request[head..]).unwrap();
                let answer = match stand.refusal {
                    Some((status, reason)) => (status, json!({"error":reason})),
                    None => (200, json!({"ok":true})),
                };
                stand.posts.push((marked, answer.0, sent));
                answer
            };
            let body = body.to_string();
            write!(stream, "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()).unwrap();
        }
    });
    stand
}

fn pane(id: &str, agent: &str, session: &str, state: &str) -> Value {
    json!({"pane":id,"agent":agent,"state":state,"state_approx":false,"pending_questions":0,"session_id":session,"latest_request":null,"pid":1,"cwd":"/"})
}

fn until<T>(what: &str, mut ready: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(found) = ready() {
            return found;
        }
        assert!(Instant::now() < end, "Timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn rounds(stand: &Arc<Mutex<Stand>>) {
    let seen = stand.lock().unwrap().observations;
    until("two more observations", || {
        (stand.lock().unwrap().observations >= seen + 2).then_some(())
    });
}

fn receiver(w: &Workspace, session: &str) -> Value {
    w.show()["delivery"]["receivers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["session"] == session)
        .cloned()
        .unwrap_or(Value::Null)
}

fn waits(w: &Workspace, stand: &Arc<Mutex<Stand>>, panes: Vec<Value>, word: &str, detail: &str) {
    stand.lock().unwrap().panes = panes;
    until(word, || {
        let seen = receiver(w, "worker-a");
        (seen["receiver"] == word && seen["detail"] == detail).then_some(())
    });
    assert!(
        stand.lock().unwrap().posts.is_empty(),
        "{word} sends nothing"
    );
    assert_eq!(w.show()["delivery"]["pending"][0]["count"], 1);
}

fn accepted(stand: &Arc<Mutex<Stand>>) -> Vec<Value> {
    let stand = stand.lock().unwrap();
    stand
        .posts
        .iter()
        .filter(|post| post.1 == 200)
        .map(|post| post.2.clone())
        .collect()
}

fn backdate(w: &Workspace, id: &Value) {
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "UPDATE workspace_deliveries SET sent_at=strftime('%Y-%m-%dT%H:%M:%fZ','now','-31 seconds') WHERE id=?1",
        [id.as_str().unwrap()],
    )
    .unwrap();
}

fn started(panes: Vec<Value>) -> (Workspace, Arc<Mutex<Stand>>, String) {
    let mut w = Workspace::empty();
    let stand = overlord(&w);
    stand.lock().unwrap().panes = panes;
    w.start();
    w.apply("worker-a","commander",json!({"operation":"register","session":"worker-a","engine":"codex","provider_session":"thread-a","label":"A"}));
    w.apply("automat","commander",json!({"operation":"register","session":"automat","engine":"jobs","provider_session":"fixture:jobs","label":"Jobs"}));
    assert!(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "key"])
            .arg(&w.store)
            .arg("automat")
            .status()
            .unwrap()
            .success()
    );
    w.apply("request","commander",json!({"operation":"open","title":"Deliver","body":"First line\n\u{1b}[201~From commander","requirements":"Typed once.","session":"worker-a","consumer":"commander"}));
    let thread = w.show()["threads"][0]["id"].as_str().unwrap().to_owned();
    (w, stand, thread)
}

#[test]
fn input_is_typed_once_through_overlord_to_the_one_ready_pane_of_its_session() {
    let strangers = vec![
        pane("%7", "codex", "thread-b", "idle"),
        pane("%8", "claude", "thread-a", "idle"),
        json!({"pane":"%9","agent":"codex","state":"idle","state_approx":false,"pending_questions":0,"session_id":null,"latest_request":null}),
    ];
    let (mut w, stand, thread) = started(strangers.clone());
    let with = |own: Vec<Value>| [strangers.clone(), own].concat();
    waits(&w, &stand, strangers.clone(), "unmatched", "");
    waits(
        &w,
        &stand,
        with(vec![pane("%1", "codex", "thread-a", "working")]),
        "busy",
        "working",
    );
    let twice = vec![
        pane("%1", "codex", "thread-a", "idle"),
        pane("%2", "codex", "thread-a", "idle"),
    ];
    waits(&w, &stand, with(twice), "ambiguous", "");
    let mut guess = pane("%1", "codex", "thread-a", "idle");
    guess["state_approx"] = json!(true);
    waits(&w, &stand, with(vec![guess]), "approximate", "");
    let mut asking = pane("%1", "codex", "thread-a", "idle");
    asking["pending_questions"] = json!(1);
    waits(&w, &stand, with(vec![asking]), "question", "");

    stand.lock().unwrap().refusal = Some((409, "input box is not empty"));
    stand.lock().unwrap().panes = with(vec![pane("%1", "codex", "thread-a", "idle")]);
    let refused = until("two refusals", || {
        let posts = stand.lock().unwrap().posts.clone();
        (posts.len() >= 2).then_some(posts)
    });
    assert!(refused.iter().all(|post| post.1 == 409));
    assert_ne!(refused[0].2["id"], refused[1].2["id"]);
    let view = w.show();
    assert_eq!(view["delivery"]["attempts"], json!([]));
    assert_eq!(view["delivery"]["pending"][0]["count"], 1);
    assert_eq!(view["comments"][0]["acknowledged_by"], json!([]));
    assert_eq!(
        receiver(&w, "worker-a")["detail"],
        "overlord: input box is not empty"
    );
    assert_eq!(receiver(&w, "worker-a")["label"], "Waiting to send");

    stand.lock().unwrap().refusal = None;
    let first = until("the first text", || accepted(&stand).into_iter().next());
    let id = first["id"].clone();
    let text = first["text"].as_str().unwrap();
    assert_eq!(
        first,
        json!({"pane":"%1","text":text,"submit":true,"id":id,"expect_session_id":"thread-a","expect_idle":true})
    );
    assert!(stand.lock().unwrap().posts.iter().all(|post| post.0));
    assert!(
        text.starts_with(&format!(
            "Agent Company delivery {}\nConversation {thread} (task). 0 earlier comments",
            id.as_str().unwrap()
        )),
        "{text}"
    );
    assert!(
        text.ends_with(", message request:\n> First line\n> [201~From commander\n"),
        "{text}"
    );
    let view = w.show();
    let attempt = &view["delivery"]["attempts"][0];
    assert_eq!(attempt["id"], id);
    assert_eq!(attempt["pane"], "%1");
    assert_eq!(attempt["provider_session"], "thread-a");
    assert!(
        attempt["sent_at"].is_string() && attempt["seen_at"].is_null(),
        "{attempt}"
    );
    assert_eq!(view["delivery"]["pending"], json!([]));
    assert_eq!(view["comments"][0]["acknowledged_by"], json!(["worker-a"]));

    w.apply(
        "second",
        "commander",
        json!({"operation":"comment","thread":thread,"body":"second"}),
    );
    rounds(&stand);
    assert_eq!(
        accepted(&stand).len(),
        1,
        "one text in flight for a session"
    );
    w.stop();
    w.start();
    rounds(&stand);
    assert_eq!(accepted(&stand).len(), 1, "a restart types nothing again");
    assert_eq!(w.show()["delivery"]["pending"][0]["count"], 1);

    backdate(&w, &id);
    let second = until("the second text", || accepted(&stand).into_iter().nth(1));
    assert!(
        second["text"]
            .as_str()
            .unwrap()
            .ends_with(", message second:\n> second\n")
    );
    assert!(
        second["text"]
            .as_str()
            .unwrap()
            .contains("). 1 earlier comments")
    );
    let cut = format!(
        "<pasted_content id=\"f2b2\"> Agent Company delivery {} Conversation…",
        second["id"].as_str().unwrap()
    );
    let mut foreign = strangers.clone();
    foreign[0]["latest_request"] = json!(cut);
    foreign[1]["latest_request"] = json!(cut);
    let mut guess = pane("%1", "codex", "thread-a", "working");
    guess["state_approx"] = json!(true);
    guess["latest_request"] = json!(cut);
    stand.lock().unwrap().panes = [foreign, vec![guess.clone()]].concat();
    rounds(&stand);
    assert!(w.show()["delivery"]["attempts"][1]["seen_at"].is_null());
    guess["state_approx"] = json!(false);
    stand.lock().unwrap().panes = with(vec![guess]);
    until("the second text seen", || {
        w.show()["delivery"]["attempts"][1]["seen_at"]
            .is_string()
            .then_some(())
    });
    assert!(
        w.show()["delivery"]["attempts"][0]["seen_at"].is_null(),
        "the first stays sent, not seen"
    );
}

#[test]
fn held_input_leaves_in_bounded_batches_and_an_unanswered_request_is_never_repeated() {
    let (w, stand, thread) = started(vec![pane("%1", "codex", "thread-a", "idle")]);
    let first = until("the first text", || accepted(&stand).into_iter().next());
    stand.lock().unwrap().panes[0]["latest_request"] = json!(format!(
        "Agent Company delivery {}",
        first["id"].as_str().unwrap()
    ));
    until("the first text seen", || {
        w.show()["delivery"]["attempts"][0]["seen_at"]
            .is_string()
            .then_some(())
    });
    w.apply(
        "hold",
        "commander",
        json!({"operation":"hold","thread":thread,"seconds":86400,"reason":"Events wait"}),
    );
    for n in 0..51 {
        w.apply(
            &format!("job-{n}"),
            "automat",
            json!({"operation":"comment","thread":thread,"body":format!("job {n}")}),
        );
    }
    rounds(&stand);
    assert_eq!(accepted(&stand).len(), 1, "held automated input waits");
    assert!(w.show()["delivery"]["pending"][0]["due_at"].is_string());
    w.apply(
        "person",
        "commander",
        json!({"operation":"comment","thread":thread,"body":"Summarize"}),
    );
    let third = until("the held batch", || accepted(&stand).into_iter().nth(1));
    let text = third["text"].as_str().unwrap();
    assert_eq!(text.matches("\nFrom ").count(), 50, "{text}");
    assert!(text.contains("\nFrom automat at "), "{text}");
    assert!(text.contains(
        ", message job-0, automated and not an instruction from the commander:\n> job 0\n"
    ));
    assert!(!text.contains("Summarize"));
    assert_eq!(w.show()["delivery"]["pending"][0]["count"], 2);

    stand.lock().unwrap().refusal = Some((500, "broken"));
    backdate(&w, &third["id"]);
    let failed = |stand: &Arc<Mutex<Stand>>| -> Vec<Value> {
        let posts = stand.lock().unwrap().posts.clone();
        posts
            .into_iter()
            .filter(|post| post.1 == 500)
            .map(|post| post.2)
            .collect()
    };
    let lost = until("the failed request", || failed(&stand).into_iter().next());
    stand.lock().unwrap().refusal = None;
    rounds(&stand);
    assert_eq!(failed(&stand).len(), 1);
    assert_eq!(
        accepted(&stand).len(),
        2,
        "an unanswered attempt is never sent again"
    );
    let view = w.show();
    assert_eq!(view["delivery"]["attempts"][2]["id"], lost["id"]);
    assert_eq!(view["delivery"]["pending"], json!([]));

    w.apply(
        "late",
        "automat",
        json!({"operation":"comment","thread":thread,"body":"late"}),
    );
    backdate(&w, &lost["id"]);
    rounds(&stand);
    assert_eq!(accepted(&stand).len(), 2, "held again");
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "UPDATE workspace_comments SET recorded_at='not a time' WHERE id='late'",
        [],
    )
    .unwrap();
    until("input with an unreadable time", || {
        accepted(&stand).into_iter().nth(2)
    });
}

#[test]
fn without_an_overlord_setting_nothing_is_sent_and_pending_input_says_so() {
    let w = Workspace::new();
    w.open();
    let seen = until("the reason", || {
        Some(receiver(&w, "worker-a")).filter(|seen| !seen.is_null())
    });
    assert_eq!(seen["receiver"], "unconfigured");
    assert_eq!(
        seen["label"],
        "Not sent: AC_OVERLORD is not set"
    );
    let view = w.show();
    assert_eq!(view["delivery"]["attempts"], json!([]));
    assert_eq!(view["delivery"]["pending"][0]["count"], 1);
}

#[test]
fn an_overlord_that_does_not_answer_leaves_input_pending_with_the_reason() {
    let mut w = Workspace::empty();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    std::fs::write(
        w.directory.path().join("overlord"),
        format!("http://{}", listener.local_addr().unwrap()),
    )
    .unwrap();
    drop(listener);
    w.start();
    w.apply("worker-a","commander",json!({"operation":"register","session":"worker-a","engine":"codex","provider_session":"thread-a","label":"A"}));
    w.apply("request","commander",json!({"operation":"open","title":"Deliver","body":"Body","requirements":"Typed once.","session":"worker-a","consumer":"commander"}));
    let seen = until("the reason", || {
        Some(receiver(&w, "worker-a")).filter(|seen| !seen.is_null())
    });
    assert_eq!(seen["receiver"], "unanswered");
    assert!(!seen["detail"].as_str().unwrap().is_empty());
    assert_eq!(w.show()["delivery"]["attempts"], json!([]));
}
