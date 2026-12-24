use super::super::Workspace;
use super::super::delivery::{Overlord, pane, until};
use serde_json::{Value, json};
use sha2::Digest;

const TASK: &str = "ws-request-task";

fn taken(w: &Workspace) -> String {
    w.open();
    let take = w.apply(
        "pick",
        "worker-a",
        json!({"operation":"take","task":TASK,"expected":w.basis()}),
    );
    take["result"]["key"].as_str().unwrap().to_owned()
}

fn row(w: &Workspace) -> Value {
    let view = w.show();
    let rows = view["home"]["blocked"].as_array().unwrap();
    rows.iter()
        .find(|row| row["task"] == TASK)
        .cloned()
        .unwrap_or_default()
}

fn on_overlord(panes: Vec<Value>) -> (Workspace, Overlord) {
    let mut w = Workspace::new();
    w.stop();
    let stand = Overlord::start(&w, panes);
    w.start();
    (w, stand)
}

fn own_pane(more: Value) -> Value {
    pane("%1", "codex", "fixture-worker-a", "working", more)
}

fn message(w: &Workspace) {
    w.apply(
        "ask",
        "commander",
        json!({"operation":"comment","thread":TASK,"body":"How far is it?"}),
    );
}

#[test]
fn a_stop_leaves_home_once_the_worker_resumes_or_a_newer_episode_replaces_it() {
    let w = Workspace::new();
    let sortie = taken(&w);
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.busy_timeout(std::time::Duration::from_secs(5)).unwrap();
    let digest: String = sha2::Sha256::digest(&sortie)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let now = w.show()["journal"]["observed_at"].clone();
    db.execute(
        "INSERT OR IGNORE INTO workspace_grants(id,session,document) SELECT 'worker-a-grant','worker-a',json_set(document,'$.id','worker-a-grant','$.session','worker-a') FROM workspace_grants LIMIT 1",
        [],
    )
    .unwrap();
    let record = |key: &str, episode: Value, said: Option<&str>| {
        let mut command = json!({"operation":"wait","task":TASK,"sortie":sortie});
        command
            .as_object_mut()
            .unwrap()
            .extend(episode.as_object().unwrap().clone());
        db.execute(
            "INSERT INTO workspace_requests(key,request,receipt) VALUES(?1,?2,?3)",
            rusqlite::params![
                key,
                json!({"key":key,"actor":"worker-a","command":command}).to_string(),
                json!({"recorded_at":now}).to_string()
            ],
        )
        .unwrap();
        if let Some(said) = said {
            db.execute(
                "INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest) VALUES(?1,?2,'worker-a',?3,?4,?5,'x')",
                rusqlite::params![key, TASK, format!("Task {TASK} worker {said}"), now.as_str(), json!({"id":key,"timestamp":now,"kind":"wait_notice","role":"assistant","origin":"ac.workspace","content":[],"record":{}}).to_string()],
            )
            .unwrap();
        }
    };
    let idle =
        |stage: &str, finished: u64| json!({"worker_idle":{"stage":stage,"finished_at":finished}});
    let key = |finished: u64, mark: &str| format!("worker-idle-{digest}-{finished:x}-{mark}");
    record(
        &key(10_000, "a"),
        idle("alert", 10_000),
        Some("a was observed idle"),
    );
    let stopped = row(&w);
    assert_eq!(stopped["state"], "stopped");
    assert!(
        stopped["reason"]
            .as_str()
            .unwrap()
            .contains("was observed idle"),
        "{stopped}"
    );
    assert_eq!(stopped["stopped"], "1970-01-01T00:00:10Z", "{stopped}");
    record(&key(10_000, "c"), idle("closed", 10_000), None);
    assert!(row(&w).is_null(), "the worker resumed");
    record(
        "worker-limit-fixture",
        json!({"worker_limit":{"finished_at":20_000}}),
        Some("a stopped at a quota limit"),
    );
    let limited = row(&w);
    assert!(
        limited["reason"].as_str().unwrap().contains("quota limit"),
        "{limited}"
    );
    record(&key(30_000, "o"), idle("observed", 30_000), None);
    assert!(
        row(&w).is_null(),
        "a later completion replaced the limit notice"
    );
}

#[test]
fn a_question_in_the_terminal_shows_only_while_overlord_reads_that_worker() {
    let (w, stand) = on_overlord(vec![own_pane(json!({"pending_questions":1}))]);
    taken(&w);
    message(&w);
    let asked = until("the open question", || {
        let row = row(&w);
        (!row.is_null()).then_some(row)
    });
    assert_eq!(asked["state"], "stopped");
    assert_eq!(asked["reason"], "its terminal has a question open");
    assert!(asked["stopped"].is_null() && asked["dated_by"] == "sortie");
    stand.set(vec![]);
    until("the closed pane", || {
        row(&w)["reason"]
            .as_str()?
            .contains("pane closed")
            .then_some(())
    });
    let waiting = w.show()["delivery"]["pending"].clone();
    for pending in waiting.as_array().unwrap() {
        for message in pending["messages"].as_array().unwrap() {
            if pending["session"] == "worker-a" {
                w.read_message(
                    "worker-a",
                    message["id"].as_str().unwrap(),
                    message["body"].as_str().unwrap(),
                );
            }
        }
    }
    let receivers = w.show()["delivery"]["receivers"].to_string();
    assert!(receivers.contains("unmatched"), "{receivers}");
    assert!(row(&w).is_null(), "nothing refreshes that old reading");
}

#[test]
fn a_reading_from_before_a_restart_shows_only_after_the_pane_is_read_again() {
    let (mut w, _stand) = on_overlord(vec![own_pane(json!({"pending_questions":1}))]);
    taken(&w);
    message(&w);
    let shown = |w: &Workspace| {
        until("the open question", || {
            let row = row(w);
            (row["reason"] == "its terminal has a question open").then_some(())
        });
    };
    shown(&w);
    w.stop();
    let address = w.directory.path().join("overlord");
    let answering = std::fs::read_to_string(&address).unwrap();
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = silent.local_addr().unwrap().port();
    std::fs::write(&address, format!("http://127.0.0.1:{port}")).unwrap();
    w.start();
    let view = w.show();
    let receivers = view["delivery"]["receivers"].to_string();
    assert!(receivers.contains("question"), "{receivers}");
    assert!(view["delivery"]["pending"][0]["count"].as_u64() > Some(0));
    let blocked = view["home"]["blocked"].to_string();
    assert!(
        !blocked.contains(TASK),
        "no pass has read it yet: {blocked}"
    );
    w.stop();
    std::fs::write(&address, answering).unwrap();
    w.start();
    shown(&w);
}

#[test]
fn an_unanswered_overlord_leaves_a_running_task_unknown_not_blocked() {
    let mut w = Workspace::new();
    w.stop();
    let (_closed, base, _stand) = Overlord::unreachable(vec![]);
    drop(_closed);
    std::fs::write(w.directory.path().join("overlord"), base).unwrap();
    w.start();
    taken(&w);
    message(&w);
    let unread = until("the unanswered reading", || {
        let row = row(&w);
        (!row.is_null()).then_some(row)
    });
    assert_eq!(unread["state"], "unknown", "{unread}");
    let reason = unread["reason"].as_str().unwrap();
    assert!(reason.starts_with("Overlord did not answer"), "{reason}");
}

#[test]
fn a_held_report_shows_the_answer_that_holds_it() {
    let w = Workspace::new();
    let sortie = taken(&w);
    let head = "b".repeat(40);
    w.apply("deliver", "worker-a", json!({"operation":"report","task":TASK,"expected":w.basis(),"sortie":sortie,"summary":"Done","commit":head,"evidence":[{"reference":"fixture","observation":"x"}],"gate":{"status":"pass","observation":"Verified"}}));
    let basis = || {
        let view = w.show();
        let threads = view["threads"].as_array().unwrap();
        threads.iter().find(|t| t["id"] == TASK).unwrap()["basis"].clone()
    };
    w.apply("offer", "commander", json!({"operation":"question","thread":TASK,"basis":basis(),"body":"Install it now?","options":[format!("Install {head}"),"Hold"],"respondent":"commander","affects":[],"supersedes":null}));
    w.apply("wait", "commander", json!({"operation":"answer","thread":TASK,"question":"offer","basis":basis(),"body":"Hold"}));
    let held = row(&w);
    assert_eq!(held["state"], "on_hold", "{held}");
    assert_eq!(held["reason"], "commander answered: Hold");
    let view = w.show();
    let comments = view["comments"].as_array().unwrap();
    let answer = comments.iter().find(|c| c["body"] == "Hold").unwrap();
    assert_eq!(held["stopped"], answer["recorded_at"]);
    assert_ne!(held["stopped"], held["since"]);
}
