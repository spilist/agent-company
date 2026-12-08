use super::Workspace;
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

/// A probe condition whose level is the exit status kept in a file, and the real reporter on it.
struct Probe {
    level: PathBuf,
    checks: PathBuf,
    reporter: Option<Child>,
}

impl Probe {
    fn new(w: &Workspace, owner: Option<&str>) -> Self {
        w.apply("probe","commander",json!({"operation":"register","session":"probe","engine":"watch","provider_session":"fixture-probe","label":"probe"}));
        assert!(
            Command::new(env!("CARGO_BIN_EXE_ac"))
                .args(["workspace", "key"])
                .arg(&w.store)
                .arg("probe")
                .output()
                .unwrap()
                .status
                .success()
        );
        let level = w.directory.path().join("level");
        let checks = w.directory.path().join("duty-checks.json");
        let mut check = json!({"subject":"probe unit","command":["sh","-c",format!("echo probing; exit $(cat {})", level.display())]});
        if let Some(owner) = owner {
            check["owner"] = json!(owner);
        }
        std::fs::write(
            &checks,
            json!({"every_seconds":1,"valid_seconds":22,"unknown_seconds":1,"checks":[check]})
                .to_string(),
        )
        .unwrap();
        Self {
            level,
            checks,
            reporter: None,
        }
    }
    fn set(&self, status: u8) {
        let next = self.level.with_extension("next");
        std::fs::write(&next, status.to_string()).unwrap();
        std::fs::rename(next, &self.level).unwrap();
    }
    fn start(&mut self, w: &Workspace) {
        self.reporter = Some(
            Command::new(env!("CARGO_BIN_EXE_ac"))
                .args(["workspace", "watch"])
                .arg(&w.endpoint)
                .arg(w.credential("probe"))
                .arg(&self.checks)
                .stderr(Stdio::null())
                .spawn()
                .unwrap(),
        );
    }
    fn stop(&mut self) {
        if let Some(mut child) = self.reporter.take() {
            child.kill().unwrap();
            child.wait().unwrap();
        }
    }
}

impl Drop for Probe {
    fn drop(&mut self) {
        self.stop();
    }
}

fn condition(w: &Workspace) -> Value {
    w.show()["conditions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["subject"] == "probe unit")
        .cloned()
        .unwrap_or(Value::Null)
}

fn posts(w: &Workspace) -> Vec<Value> {
    w.show()["comments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["actor"] == "probe")
        .cloned()
        .collect()
}

fn until(what: &str, seconds: u64, done: impl Fn() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(
            started.elapsed() < Duration::from_secs(seconds),
            "timed out waiting until {what}"
        );
        std::thread::sleep(Duration::from_millis(150));
    }
}

/// Several further rounds of the reporter, in which nothing more may be posted.
fn rounds() {
    std::thread::sleep(Duration::from_millis(3500));
}

fn conversation(w: &Workspace, key: &str, session: &str) -> String {
    w.apply(key,"commander",json!({"operation":"discuss","target":{"kind":"session","id":session},"body":"Standing conversation for this session's conditions","session":session}))["result"]["thread"].as_str().unwrap().to_owned()
}

fn main(w: &Workspace) -> String {
    let thread = w.apply("main-intent","commander",json!({"operation":"discuss","target":{"kind":"main"},"body":"Main owns what nobody else does.","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    w.apply("commission","commander",json!({"operation":"commission","role":"main","sessions":["worker-a"],"scope":{"kind":"company"},"capabilities":["manage"],"source":w.show()["comments"][0]["source"],"reason":"Fixture main"}));
    w.apply("bind-main","worker-a",json!({"operation":"bind","commission":"commission","generation":0,"session":"worker-a","reason":"Fixture main binding","evidence":[{"reference":"fixture","observation":"The session is registered."}]}));
    thread
}

#[test]
fn an_owned_condition_posts_once_per_occurrence_across_restarts_of_reporter_and_controller() {
    let mut w = Workspace::new();
    let thread = conversation(&w, "owner-conversation", "worker-b");
    let mut probe = Probe::new(&w, Some("worker-b"));
    probe.set(1);
    probe.start(&w);
    until("the owner is told", 20, || posts(&w).len() == 1);
    let first = posts(&w)[0].clone();
    assert_eq!(first["thread"], thread.as_str());
    assert!(first["body"].as_str().unwrap().contains("probe unit"));
    let shown = condition(&w);
    assert_eq!(shown["occurrence"]["waiting"], false);
    assert_eq!(shown["occurrence"]["told"], thread.as_str());
    rounds();
    probe.stop();
    probe.start(&w);
    rounds();
    probe.stop();
    w.stop();
    w.start();
    probe.start(&w);
    rounds();
    assert_eq!(posts(&w).len(), 1, "one occurrence is told once");
    assert_eq!(condition(&w)["occurrence"]["id"], shown["occurrence"]["id"]);
    probe.set(0);
    until("the occurrence ends", 20, || {
        condition(&w)["level"] == "ok" && condition(&w)["occurrence"].is_null()
    });
    probe.set(1);
    until("the second occurrence is told", 20, || posts(&w).len() == 2);
    rounds();
    let all = posts(&w);
    assert_eq!(all.len(), 2);
    assert_ne!(all[0]["id"], all[1]["id"]);
    let count = w.show()["occurrences"].clone();
    assert_eq!(count["began"], 2);
    assert_eq!(count["told_owner"], 2);
    assert_eq!(count["open"], 1);
}

#[test]
fn a_condition_that_flaps_through_unknown_is_one_occurrence_and_one_post() {
    let w = Workspace::new();
    conversation(&w, "owner-conversation", "worker-b");
    let mut probe = Probe::new(&w, Some("worker-b"));
    probe.set(1);
    probe.start(&w);
    until("the owner is told", 20, || posts(&w).len() == 1);
    let id = condition(&w)["occurrence"]["id"].clone();
    for _ in 0..2 {
        probe.set(7);
        until("the check cannot tell", 20, || {
            condition(&w)["level"] == "unknown"
        });
        rounds();
        probe.set(1);
        until("attention is read again", 20, || {
            condition(&w)["level"] == "attention"
        });
    }
    rounds();
    assert_eq!(posts(&w).len(), 1);
    assert_eq!(condition(&w)["occurrence"]["id"], id);
    assert_eq!(w.show()["occurrences"]["began"], 1);
}

#[test]
fn an_ownerless_occurrence_waits_on_the_board_and_reaches_main_once_under_its_hold() {
    let w = Workspace::new();
    let thread = main(&w);
    w.apply("hold","commander",json!({"operation":"hold","thread":thread,"seconds":3600,"reason":"Conditions may wait for a batch"}));
    w.apply(
        "read-intent",
        "worker-a",
        json!({"operation":"acknowledge","thread":thread,"comment":"main-intent"}),
    );
    // A check that names main as its owner has no owner.
    let mut probe = Probe::new(&w, Some("worker-a"));
    probe.set(1);
    probe.start(&w);
    until("main is told", 20, || posts(&w).len() == 1);
    let post = posts(&w)[0].clone();
    assert_eq!(post["thread"], thread.as_str());
    assert_eq!(post["actor"], "probe");
    let shown = condition(&w);
    assert_eq!(shown["occurrence"]["waiting"], true);
    assert_eq!(shown["occurrence"]["cause"], "attention");
    assert!(shown["occurrence"]["began_at"].is_string());
    rounds();
    assert_eq!(posts(&w).len(), 1);
    let view = w.show();
    assert_eq!(view["occurrences"]["told_main"], 1);
    assert_eq!(view["occurrences"]["told_owner"], 0);
    let held = view["delivery"]["pending"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["thread"] == thread.as_str())
        .cloned()
        .unwrap_or(Value::Null);
    assert!(held["due_at"].is_string(), "{view:#}");
}

#[test]
fn a_reporter_that_stops_yields_one_occurrence_that_waits() {
    let w = Workspace::new();
    let mut probe = Probe::new(&w, None);
    probe.set(0);
    probe.start(&w);
    until("the condition is fine", 20, || {
        condition(&w)["level"] == "ok"
    });
    probe.stop();
    until("silence becomes an occurrence", 40, || {
        !condition(&w)["occurrence"].is_null()
    });
    let shown = condition(&w);
    assert_eq!(shown["stale"], true);
    assert_eq!(shown["occurrence"]["cause"], "unknown");
    assert_eq!(shown["occurrence"]["waiting"], true);
    rounds();
    let view = w.show();
    assert_eq!(view["occurrences"]["began"], 1);
    assert_eq!(view["occurrences"]["untold"], 1);
    assert_eq!(condition(&w)["occurrence"]["id"], shown["occurrence"]["id"]);
    assert_eq!(posts(&w), Vec::<Value>::new());
}
