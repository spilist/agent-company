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
        Self::settling(w, owner, 1)
    }
    fn settling(w: &Workspace, owner: Option<&str>, settle: u64) -> Self {
        w.apply("probe","commander",json!({"operation":"register","session":"probe","engine":"watch","provider_session":"fixture-probe","label":"probe"}));
        let mut key = Command::new(env!("CARGO_BIN_EXE_ac"));
        key.args(["workspace", "key"]).arg(&w.store).arg("probe");
        assert!(key.output().unwrap().status.success());
        let level = w.directory.path().join("level");
        let checks = w.directory.path().join("duty-checks.json");
        let check = json!({"subject":"probe unit","owner":owner,"command":["sh","-c",format!("echo probing; exit $(cat {})", level.display())]});
        std::fs::write(
            &checks,
            json!({"every_seconds":1,"valid_seconds":22,"unknown_seconds":1,"settle_seconds":settle,"checks":[check]})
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
    fn watch(&self, w: &Workspace) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
        command
            .args(["workspace", "watch"])
            .arg(&w.endpoint)
            .arg(w.credential("probe"))
            .arg(&self.checks);
        command
    }
    fn report(&self, w: &Workspace, status: u8) {
        self.set(status);
        assert!(self.watch(w).arg("--once").status().unwrap().success());
    }
    fn start(&mut self, w: &Workspace) {
        self.reporter = Some(self.watch(w).stderr(Stdio::null()).spawn().unwrap());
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
    posts_by(w, "probe")
}

pub(super) fn posts_by(w: &Workspace, actor: &str) -> Vec<Value> {
    let view = w.show();
    // A fresh fixture can cross one daily retro. Keep even unexpected duty keys visible.
    let retro = view["retro"]["latest"]["id"]
        .as_str()
        .map(|id| format!("{id}-body"));
    view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["actor"] == actor && retro.as_ref().is_none_or(|id| c["id"] != *id))
        .cloned()
        .collect()
}

pub(super) fn until(what: &str, seconds: u64, done: impl Fn() -> bool) {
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

pub(super) fn main(w: &Workspace) -> String {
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
    probe.report(&w, 1);
    let initial = posts(&w);
    assert_eq!(initial.len(), 1);
    let first = &initial[0];
    assert_eq!(first["thread"], thread.as_str());
    let body = first["body"].as_str().unwrap();
    assert!(body.contains("needs attention: probe unit"), "{body}");
    let instruction = body.find("not an instruction").unwrap();
    let observed = body.find("quoted as data: \"probing\"").unwrap();
    assert!(instruction < observed, "{body}");
    let shown = condition(&w);
    assert_eq!(shown["occurrence"]["placement"], "owner");
    assert_eq!(shown["occurrence"]["state"], "told worker-b");
    assert_eq!(shown["occurrence"]["told"], thread.as_str());
    probe.report(&w, 1);
    let repeated = condition(&w);
    assert_ne!(repeated["report_sequence"], shown["report_sequence"]);
    assert_eq!(posts(&w), initial);
    w.stop();
    w.start();
    probe.report(&w, 1);
    let restarted = condition(&w);
    assert_ne!(restarted["report_sequence"], repeated["report_sequence"]);
    assert_eq!(posts(&w), initial, "one occurrence is told once");
    assert_eq!(restarted["occurrence"]["id"], shown["occurrence"]["id"]);
    probe.set(0);
    probe.start(&w);
    until("the occurrence ends", 20, || {
        condition(&w)["level"] == "ok" && condition(&w)["occurrence"].is_null()
    });
    probe.set(1);
    until("the second occurrence is told", 20, || posts(&w).len() == 2);
    probe.stop();
    probe.report(&w, 1);
    let all = posts(&w);
    assert_eq!(all.len(), 2);
    assert_ne!(all[0]["id"], all[1]["id"]);
    let count = w.show()["occurrences"].clone();
    assert_eq!(count["began"], 2);
    assert_eq!(count["told_owner"], 2);
    assert_eq!(count["open"], 1);
}

/// An owned condition at attention that leaves for another level twice and returns each time:
/// the occurrence and its one post stay the same.
fn flaps(settle: u64, status: u8, level: &str) -> (Workspace, Probe) {
    let w = Workspace::new();
    conversation(&w, "owner-conversation", "worker-b");
    let mut probe = Probe::settling(&w, Some("worker-b"), settle);
    probe.set(1);
    probe.start(&w);
    until("the owner is told", 20, || posts(&w).len() == 1);
    let id = condition(&w)["occurrence"]["id"].clone();
    for _ in 0..2 {
        probe.set(status);
        until("the other level is read", 20, || {
            condition(&w)["level"] == level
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
    (w, probe)
}

#[test]
fn a_condition_that_flaps_through_unknown_is_one_occurrence_and_one_post() {
    flaps(1, 7, "unknown");
}

#[test]
fn a_flap_to_fine_shorter_than_the_settle_time_is_the_same_occurrence() {
    let (w, probe) = flaps(12, 0, "ok");
    probe.set(0);
    until("fine has settled", 40, || {
        condition(&w)["level"] == "ok" && condition(&w)["occurrence"].is_null()
    });
}

#[test]
fn an_ownerless_occurrence_waits_without_telling_main() {
    let w = Workspace::new();
    let thread = main(&w);
    let before = w.show()["comments"].clone();
    // A check that names main as its owner has no owner.
    let probe = Probe::new(&w, Some("worker-a"));
    probe.report(&w, 1);
    probe.report(&w, 1);
    let view = w.show();
    let shown = condition(&w);
    assert_eq!(view["comments"], before);
    assert!(posts(&w).is_empty());
    assert_eq!(view["main_conversation"], thread.as_str());
    assert_eq!(shown["occurrence"]["placement"], "waiting");
    assert_eq!(shown["occurrence"]["state"], "nobody notified · waiting");
    assert_eq!(shown["occurrence"]["cause"], "attention");
    assert_eq!(shown["occurrence"]["began_at"], shown["since"]);
    assert_eq!(view["occurrences"]["began"], 1);
    assert_eq!(view["occurrences"]["untold"], 1);
    assert_eq!(view["occurrences"]["told_main"], 0);
    assert_eq!(view["occurrences"]["told_owner"], 0);
}

#[test]
fn an_opted_in_check_reaches_main_once_across_restarts_and_only_while_failing() {
    use super::delivery::{Overlord, pane};
    let mut w = Workspace::new();
    let probe = Probe::settling(&w, None, 300);
    let mut checks: Value = serde_json::from_slice(&std::fs::read(&probe.checks).unwrap()).unwrap();
    checks["checks"][0]["notify_main_if_unowned"] = json!(true);
    std::fs::write(&probe.checks, checks.to_string()).unwrap();
    probe.report(&w, 1);
    assert!(posts(&w).is_empty());
    let thread = main(&w);
    probe.report(&w, 0);
    assert!(posts(&w).is_empty(), "fine while settling");
    probe.report(&w, 1);
    assert_eq!(posts(&w)[0]["thread"], thread);
    w.stop();
    let receiver = pane("%1", "codex", "fixture-worker-a", "idle", json!({}));
    let stand = Overlord::start(&w, vec![receiver]);
    w.start();
    probe.report(&w, 1);
    until("the alert reaches main's pane", 20, || {
        stand.posts(200).iter().any(|post| {
            let text = post["text"].as_str().unwrap();
            post["expect_session_id"] == "fixture-worker-a" && text.contains("probe unit")
        })
    });
    assert_eq!(posts(&w).len(), 1);
    assert_eq!(w.show()["occurrences"]["told_main"], 1);
}

#[test]
fn a_reporter_that_stops_is_one_outage_that_the_controller_raises_to_main_once() {
    let w = Workspace::new();
    let thread = main(&w);
    let mut probe = Probe::new(&w, None);
    probe.set(0);
    probe.start(&w);
    until("the condition is fine", 20, || {
        condition(&w)["level"] == "ok"
    });
    probe.stop();
    until("silence becomes an outage", 40, || {
        !condition(&w)["occurrence"].is_null()
    });
    until("main is told", 10, || posts_by(&w, "controller").len() == 1);
    let shown = condition(&w);
    assert_eq!(shown["stale"], true);
    assert_eq!(shown["occurrence"]["kind"], "outage");
    assert_eq!(
        shown["occurrence"]["state"],
        "reporter silent · raised to main"
    );
    rounds();
    let view = w.show();
    assert_eq!(view["occurrences"]["outages"], 1);
    assert_eq!(view["occurrences"]["outages_told"], 1);
    assert_eq!(view["occurrences"]["began"], 0);
    let told = posts_by(&w, "controller");
    assert_eq!(told.len(), 1);
    assert_eq!(told[0]["thread"], thread.as_str());
    assert_eq!(posts(&w), Vec::<Value>::new());
}

fn observe(w: &Workspace, key: &str, levels: [&str; 2]) {
    w.apply(key,"worker-b",json!({"operation":"observe","valid_seconds":1,"unknown_seconds":3,"settle_seconds":4,"readings":[
        {"subject":"first","level":levels[0],"summary":""},{"subject":"second","level":levels[1],"summary":""}]}));
}

pub(super) fn stored(w: &Workspace, query: &str) -> i64 {
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.busy_timeout(Duration::from_secs(10)).unwrap();
    db.query_row(query, [], |r| r.get(0)).unwrap()
}

/// The controller is what acts here, so the reports are sent directly with a one-second validity.
#[test]
fn silence_past_the_limit_is_told_once_per_outage_and_brief_silence_never() {
    let w = Workspace::new();
    let stale = main(&w);
    let recent = w.apply("later-main","commander",json!({"operation":"discuss","target":{"kind":"main"},"body":"A later conversation on main.","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    assert_eq!(w.show()["main_conversation"], recent.as_str());
    // Another session writing in the older conversation does not move where these posts go.
    w.apply(
        "redirect",
        "worker-b",
        json!({"operation":"comment","thread":stale,"body":"An unrelated remark"}),
    );
    assert_eq!(w.show()["main_conversation"], recent.as_str());
    // Nobody else can take the key of the controller's post or of another reporter's.
    for key in [
        "duty-occurrence-1-controller",
        "duty-occurrence-1-worker-b",
        "duty-anything",
    ] {
        w.reject(
            key,
            "worker-a",
            json!({"operation":"comment","thread":stale,"body":"Taking a key"}),
        );
    }
    observe(&w, "report-1", ["ok", "ok"]);
    until("the reporter is silent", 10, || {
        w.show()["conditions"][0]["stale"] == true
    });
    observe(&w, "report-2", ["ok", "ok"]);
    assert_eq!(w.show()["occurrences"]["outages"], 0);
    until("the outage is told", 20, || {
        posts_by(&w, "controller").len() == 1
    });
    let post = posts_by(&w, "controller")[0].clone();
    assert_eq!(post["id"], "duty-occurrence-1-controller");
    assert_eq!(post["thread"], recent.as_str());
    let body = post["body"].as_str().unwrap();
    assert!(body.contains("Reporter worker-b has gone quiet"), "{body}");
    assert!(body.contains("2 standing condition"), "{body}");
    // Back and down again inside the settle time is the same outage and no second post.
    observe(&w, "report-3", ["ok", "ok"]);
    std::thread::sleep(Duration::from_secs(7));
    assert_eq!(w.show()["occurrences"]["outages"], 1);
    assert_eq!(posts_by(&w, "controller").len(), 1);
    let open =
        "SELECT COUNT(*) FROM workspace_occurrences WHERE kind='outage' AND ended_at IS NULL";
    assert_eq!(stored(&w, open), 1);
    let started = Instant::now();
    let mut round = 0;
    while stored(&w, open) == 1 {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the outage never ended"
        );
        round += 1;
        observe(&w, &format!("steady-{round}"), ["ok", "ok"]);
        std::thread::sleep(Duration::from_millis(300));
    }
    assert!(
        started.elapsed() >= Duration::from_secs(3),
        "ended before the settle time"
    );
    assert_eq!(w.show()["occurrences"]["began"], 0);
    // A key that another author already holds leaves the next outage recorded and untold, and
    // neither the clock nor the reporter's next report fails on it.
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.busy_timeout(Duration::from_secs(10)).unwrap();
    db.execute("INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest) SELECT 'duty-occurrence-2-controller',thread,'worker-a',body,recorded_at,source,digest FROM workspace_comments WHERE id='redirect'", []).unwrap();
    until("the second outage is recorded", 20, || {
        w.show()["occurrences"]["outages"] == 2
    });
    rounds();
    let view = w.show();
    assert_eq!(
        view["conditions"][0]["occurrence"]["state"],
        "reporter silent · waiting"
    );
    assert_eq!(view["occurrences"]["outages_told"], 1);
    assert_eq!(posts_by(&w, "controller").len(), 1);
    observe(&w, "report-after", ["attention", "ok"]);
    let view = w.show();
    assert_eq!(view["occurrences"]["began"], 1);
    assert_eq!(view["occurrences"]["untold"], 1);
}

#[test]
fn silence_does_not_count_toward_the_time_a_condition_stays_unknown() {
    let w = Workspace::new();
    let report = |key: &str| {
        w.apply(key,"worker-a",json!({"operation":"observe","valid_seconds":1,"unknown_seconds":4,"settle_seconds":0,"readings":[
            {"subject":"probe","level":"unknown","summary":""}]}));
    };
    report("first");
    std::thread::sleep(Duration::from_secs(7));
    report("back");
    let returned = Instant::now();
    assert_eq!(w.show()["occurrences"]["began"], 0);
    let mut round = 0;
    while w.show()["occurrences"]["began"] == 0 {
        assert!(
            returned.elapsed() < Duration::from_secs(30),
            "unknown never lasted"
        );
        round += 1;
        report(&format!("steady-{round}"));
        std::thread::sleep(Duration::from_millis(300));
    }
    assert!(
        returned.elapsed() >= Duration::from_secs(4),
        "counted the silence"
    );
    assert_eq!(w.show()["conditions"][0]["occurrence"]["cause"], "unknown");
}

#[test]
fn an_occurrence_with_nowhere_to_go_waits_and_an_owner_without_a_conversation_is_none() {
    let w = Workspace::new();
    let probe = Probe::new(&w, Some("worker-b"));
    probe.report(&w, 1);
    let shown = condition(&w);
    assert_eq!(shown["occurrence"]["placement"], "waiting");
    assert_eq!(shown["occurrence"]["state"], "nobody notified · waiting");
    assert_eq!(w.show()["main_conversation"], Value::Null);
    assert_eq!(posts(&w), Vec::<Value>::new());
    // Main becoming available does not place it; an eligible owner does.
    main(&w);
    probe.report(&w, 1);
    assert!(posts(&w).is_empty());
    let thread = conversation(&w, "owner-conversation", "worker-b");
    probe.report(&w, 1);
    assert_eq!(posts(&w).len(), 1);
    assert_eq!(posts(&w)[0]["thread"], thread.as_str());
    assert_eq!(condition(&w)["occurrence"]["id"], shown["occurrence"]["id"]);
    assert_eq!(condition(&w)["occurrence"]["placement"], "owner");
}

#[test]
fn the_record_drops_ended_occurrences_that_are_old_or_beyond_the_newest() {
    let w = Workspace::new();
    {
        let mut db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
        db.busy_timeout(Duration::from_secs(10)).unwrap();
        let tx = db.transaction().unwrap();
        for n in 0..2000 {
            tx.execute("INSERT INTO workspace_occurrences(kind,source,subject,cause,began_at,ended_at) VALUES ('condition','worker-a',?1,'attention',strftime('%Y-%m-%dT%H:%M:%fZ','now','-1 hours'),strftime('%Y-%m-%dT%H:%M:%fZ','now'))", [format!("filler {n}")]).unwrap();
        }
        tx.execute("INSERT INTO workspace_occurrences(kind,source,subject,cause,began_at,ended_at) VALUES ('condition','worker-a','old','attention',strftime('%Y-%m-%dT%H:%M:%fZ','now','-40 days'),strftime('%Y-%m-%dT%H:%M:%fZ','now','-39 days'))", []).unwrap();
        tx.commit().unwrap();
    }
    w.apply("begin","worker-a",json!({"operation":"observe","valid_seconds":600,"readings":[{"subject":"new","level":"attention","summary":"wai\u{2028}ting \u{202e}70\u{200b} minutes"}]}));
    assert_eq!(w.show()["conditions"][0]["summary"], "waiting 70 minutes");
    let hidden = w
        .command("hidden-subject","worker-a",json!({"operation":"observe","valid_seconds":600,"readings":[{"subject":"new\u{202e}","level":"ok","summary":""}]}))
        .output()
        .unwrap();
    assert!(!hidden.status.success());
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let count = |filter: &str| -> i64 {
        db.query_row(
            &format!("SELECT COUNT(*) FROM workspace_occurrences WHERE {filter}"),
            [],
            |r| r.get(0),
        )
        .unwrap()
    };
    assert_eq!(count("subject='old'"), 0, "older than the kept days");
    assert_eq!(
        count("subject IN ('filler 0','filler 1')"),
        0,
        "beyond the newest"
    );
    assert_eq!(count("subject='filler 2'"), 1);
    assert_eq!(count("1"), 1999);
    assert_eq!(count("subject='new' AND ended_at IS NULL"), 1);
}
