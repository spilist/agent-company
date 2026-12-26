use super::{Workspace, delivery};
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

#[path = "duty_notice_filter.rs"]
mod notice_filter;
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
    /// The occurrences in the receipt of a report of the same failure under this probe's identity.
    fn observe(&self, w: &Workspace, key: &str) -> Value {
        w.apply(key,"probe",json!({"operation":"observe","valid_seconds":22,"unknown_seconds":1,"settle_seconds":300,"readings":[{"subject":"probe unit","level":"attention","summary":"probing"}]}))["result"]["occurrences"].clone()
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
    let row = w.show()["conditions"][0].clone();
    assert!(row.is_null() || row["subject"] == "probe unit");
    row
}

fn posts(w: &Workspace) -> Vec<Value> {
    posts_by(w, "probe")
}

fn only_post_to(w: &Workspace, actor: &str, thread: &str) -> Value {
    let mut sent = posts_by(w, actor);
    assert_eq!(sent.len(), 1, "expected one post by {actor} to {thread}");
    let post = sent.pop().unwrap();
    assert_eq!(post["thread"], thread);
    post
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

pub(super) fn conversation(w: &Workspace, key: &str, session: &str) -> String {
    w.apply(key,"commander",json!({"operation":"discuss","target":{"kind":"session","id":session},"body":"Standing conversation for this session's conditions","session":session}))["result"]["thread"].as_str().unwrap().to_owned()
}

pub(super) fn main(w: &Workspace) -> String {
    let thread = w.apply("main-intent","commander",json!({"operation":"discuss","target":{"kind":"main"},"body":"Main owns what nobody else does.","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    w.apply("commission","commander",json!({"operation":"commission","role":"main","sessions":["worker-a"],"scope":{"kind":"company"},"capabilities":["manage"],"source":w.show()["comments"][0]["source"],"reason":"Fixture main"}));
    w.apply("bind-main","worker-a",json!({"operation":"bind","commission":"commission","generation":0,"session":"worker-a","reason":"Fixture main binding","evidence":[{"reference":"fixture","observation":"The session is registered."}]}));
    w.read_message(
        "worker-a",
        "main-intent",
        "Main owns what nobody else does.",
    );
    thread
}

#[test]
fn an_owned_condition_posts_once_per_occurrence_across_restarts_of_reporter_and_controller() {
    let mut w = Workspace::new();
    let mut probe = Probe::settling(&w, Some("worker-b"), 12);
    // Follow a single occurrence from no destination to an eligible owner.
    probe.report(&w, 1);
    let waiting = w.show();
    let id = &waiting["conditions"][0]["occurrence"]["id"];
    assert_eq!(waiting["main_conversation"], Value::Null);
    main(&w);
    probe.report(&w, 1);
    assert!(posts(&w).is_empty());
    let thread = conversation(&w, "owner-conversation", "worker-b");
    probe.report(&w, 1);
    let first = only_post_to(&w, "probe", &thread);
    let body = first["body"].as_str().unwrap();
    assert!(body.contains("needs attention: probe unit"), "{body}");
    let instruction = body.find("not an instruction").unwrap();
    let observed = body.find("quoted as data: \"probing\"").unwrap();
    assert!(instruction < observed, "{body}");
    let shown = condition(&w);
    assert_eq!(shown["occurrence"]["id"], *id);
    assert_eq!(shown["occurrence"]["placement"], "owner");
    assert_eq!(shown["occurrence"]["state"], "told worker-b");
    assert_eq!(shown["occurrence"]["told"], thread.as_str());
    w.stop();
    w.start();
    probe.report(&w, 1);
    let restarted = condition(&w);
    assert_ne!(restarted["report_sequence"], shown["report_sequence"]);
    assert_eq!(posts(&w), [first], "one occurrence is told once");
    assert_eq!(restarted["occurrence"]["id"], shown["occurrence"]["id"]);
    probe.start(&w);
    flaps_then_settle(&w, &probe);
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

/// Until the final settled OK, Duty.lean's an_open_occurrence_stays_the_same_one applies.
fn flaps_then_settle(w: &Workspace, probe: &Probe) {
    let id = condition(w)["occurrence"]["id"].clone();
    for (status, level) in [(7, "unknown"), (0, "ok")] {
        probe.set(status);
        until("level changes", 20, || condition(w)["level"] == level);
        // Cross the unknown limit but stay inside the long fine-settling window.
        std::thread::sleep(Duration::from_millis(3500));
        probe.set(1);
        until("attention", 20, || condition(w)["level"] == "attention");
        assert_eq!(condition(w)["occurrence"]["id"], id);
    }
    assert_eq!(w.show()["occurrences"]["began"], 1);
    assert_eq!(posts(w).len(), 1);
    probe.set(0);
    until("fine has settled", 40, || {
        let row = condition(w);
        row["level"] == "ok" && row["occurrence"].is_null()
    });
}

#[test]
fn a_check_without_an_eligible_owner_waits_until_it_opts_in_to_telling_main_once() {
    let mut w = Workspace::new();
    // Main itself is no eligible owner, even with a conversation of its own.
    let probe = Probe::settling(&w, Some("worker-a"), 300);
    let thread = main(&w);
    conversation(&w, "main-session", "worker-a");
    w.read_message(
        "worker-a",
        "main-session",
        "Standing conversation for this session's conditions",
    );
    conversation(&w, "other-session", "worker-b");
    let before = w.show()["comments"].clone();
    probe.report(&w, 1);
    let view = w.show();
    let shown = &view["conditions"][0];
    assert_eq!(view["comments"], before);
    assert_ne!(view["main_conversation"], thread.as_str());
    assert_eq!(shown["occurrence"]["placement"], "waiting");
    assert_eq!(shown["occurrence"]["state"], "nobody notified · waiting");
    assert_eq!(shown["occurrence"]["cause"], "attention");
    assert_eq!(shown["occurrence"]["began_at"], shown["since"]);
    let counts = |view: &Value| {
        ["began", "untold", "told_main", "told_owner"].map(|key| view["occurrences"][key].clone())
    };
    assert_eq!(counts(&view), [1, 1, 0, 0]);
    let untold = probe.observe(&w, "untold");
    assert_eq!(untold["open"][0]["told"], false);
    assert_eq!(untold["sessions"], json!(["worker-a", "worker-b"]));

    let mut checks: Value = serde_json::from_slice(&std::fs::read(&probe.checks).unwrap()).unwrap();
    checks["checks"][0]["owner"] = Value::Null;
    checks["checks"][0]["notify_main_if_unowned"] = json!(true);
    std::fs::write(&probe.checks, checks.to_string()).unwrap();
    probe.report(&w, 0);
    assert!(posts(&w).is_empty(), "no fallback while fine");
    probe.report(&w, 1);
    let operations = w.show()["main_conversation"].as_str().unwrap().to_owned();
    only_post_to(&w, "probe", &operations);
    let stand = restart_with_main(&mut w);
    probe.report(&w, 1);
    delivered_once(&stand, "probe unit");
    assert_eq!(posts(&w).len(), 1);
    assert_eq!(counts(&w.show()), [1, 0, 1, 0]);
    let told = probe.observe(&w, "told");
    assert_eq!(told["open"][0]["told"], true);
    assert!(told.get("sessions").is_none() && told.get("conversations").is_none());
}

fn restart_with_main(w: &mut Workspace) -> delivery::Overlord {
    w.stop();
    let receiver = delivery::pane("%1", "codex", "fixture-worker-a", "idle", json!({}));
    let stand = delivery::Overlord::start(w, vec![receiver]);
    w.start();
    stand
}

fn delivered_once(stand: &delivery::Overlord, subject: &str) {
    let alert = |p: &Value| p["text"].as_str().unwrap().contains(subject);
    until("main's pane", 20, || stand.posts(200).iter().any(alert));
    stand.rounds();
    let alerts = stand.posts(200).into_iter().filter(alert);
    let recipients: Vec<_> = alerts.map(|p| p["expect_session_id"].clone()).collect();
    assert_eq!(recipients, ["fixture-worker-a"]);
}

// Move the fixture's initial report as a whole, without changing any timer.
pub(super) fn age_first_report(w: &Workspace, seconds: u32, timers: [u32; 3]) {
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.busy_timeout(Duration::from_secs(10)).unwrap();
    let [valid, unknown, settle] = timers;
    let shift = "UPDATE workspace_readings SET since=strftime('%Y-%m-%dT%H:%M:%fZ',since,'-'||?1||' seconds'),
        observed_at=strftime('%Y-%m-%dT%H:%M:%fZ',observed_at,'-'||?1||' seconds')
        WHERE valid_seconds=?2 AND unknown_seconds=?3 AND settle_seconds=?4";
    let args = [seconds, valid, unknown, settle];
    assert_eq!(db.execute(shift, args).unwrap(), 1);
}

#[test]
fn a_reporter_that_stops_is_one_outage_that_the_controller_raises_to_main_once() {
    let mut w = Workspace::new();
    let thread = main(&w);
    let mut probe = Probe::new(&w, None);
    probe.set(0);
    probe.start(&w);
    until("a fine report", 20, || condition(&w)["level"] == "ok");
    probe.stop();
    // A fresh OK sight starts neither a condition nor an outage. Leave a real idle
    // wakeup before expiry and charge the skipped prefix to the same deadline.
    const SKIP: u32 = 16;
    age_first_report(&w, SKIP, [22, 1, 1]);
    assert_eq!(condition(&w)["level"], "ok");
    until("silence becomes an outage", 40 - u64::from(SKIP), || {
        !condition(&w)["occurrence"].is_null()
    });
    let shown = condition(&w);
    assert_eq!(shown["stale"], true);
    let outage = &shown["occurrence"];
    assert_eq!(outage["kind"], "outage");
    assert_eq!(outage["state"], "reporter silent · raised to main");
    let age = "SELECT CAST(ROUND((julianday(c.recorded_at)-julianday(r.observed_at))*86400000) AS INTEGER)
        FROM workspace_comments c JOIN workspace_readings r ON r.source='probe' WHERE c.id='duty-occurrence-1-controller'";
    let ms = stored(&w, age);
    assert!((24_000..=40_000).contains(&ms), "alert at age {ms} ms");
    delivered_once(&restart_with_main(&mut w), "Reporter probe has gone quiet");
    // Re-enter settlement before replacing the stale row, even on an idle controller.
    probe.report(&w, 0);
    let view = w.show();
    assert_eq!(view["occurrences"]["outages"], 1);
    assert_eq!(view["occurrences"]["outages_told"], 1);
    assert_eq!(view["occurrences"]["began"], 0);
    let operations = w.show()["main_conversation"].as_str().unwrap().to_owned();
    assert_ne!(operations, thread);
    only_post_to(&w, "controller", &operations);
    assert!(posts(&w).is_empty());
}
fn sustain(since: Instant, minimum: u64, report: impl Fn(&str) -> Value, done: impl Fn() -> bool) {
    let mut round = 0;
    while !done() {
        assert!(since.elapsed() < Duration::from_secs(30), "no transition");
        std::thread::sleep(Duration::from_millis(300));
        round += 1;
        report(&format!("steady-{round}"));
    }
    let elapsed = since.elapsed();
    let minimum = Duration::from_secs(minimum);
    assert!(elapsed >= minimum, "early transition at {elapsed:?}");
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
    // Another session writing in the older conversation does not move where these posts go.
    let remark = json!({"operation":"comment","thread":stale,"body":"An unrelated remark"});
    w.apply("redirect", "worker-b", remark.clone());
    assert_ne!(w.show()["main_conversation"], recent.as_str());
    // Nobody else can take the key of the controller's post or of another reporter's.
    for key in [
        "duty-occurrence-1-controller",
        "duty-occurrence-1-worker-b",
        "duty-anything",
    ] {
        w.reject(key, "worker-a", remark.clone());
    }
    let report = |key: &str, levels: &[&str]| {
        let readings: Vec<_> = ["first", "second"]
            .iter()
            .zip(levels)
            .map(|(subject, level)| json!({"subject":subject,"level":level,"summary":""}))
            .collect();
        w.apply(key,"worker-b",json!({"operation":"observe","valid_seconds":1,"unknown_seconds":3,"settle_seconds":4,"readings":readings}))
    };
    let silent = || w.show()["conditions"][0]["stale"] == true;
    report("report-1", &["ok", "ok"]);
    until("brief silence", 10, silent);
    report("report-2", &["ok", "ok"]);
    assert_eq!(w.show()["occurrences"]["outages"], 0);
    let notices = || posts_by(&w, "controller");
    until("a controller post", 20, || !notices().is_empty());
    let operations = w.show()["main_conversation"].as_str().unwrap().to_owned();
    assert_ne!(operations, recent.as_str());
    let post = only_post_to(&w, "controller", &operations);
    assert_eq!(post["id"], "duty-occurrence-1-controller");
    let body = post["body"].as_str().unwrap();
    assert!(body.contains("Reporter worker-b has gone quiet"), "{body}");
    assert!(body.contains("2 standing condition"), "{body}");
    // Keep the second subject's occurrence through silence until it is dropped.
    let failing = |key: &str| report(key, &["ok", "attention"]);
    let back = failing("report-3");
    let active = back["result"]["occurrences"]["open"][0]["id"]
        .as_i64()
        .expect("attention should open an occurrence for the second subject");
    // The transaction above rechecked lasting silence. an_outage_begins_once
    // covers both durations, so observe the next gap as soon as it is stale.
    until("silent again", 10, silent);
    assert_eq!(w.show()["occurrences"]["outages"], 1);
    let open =
        "SELECT COUNT(*) FROM workspace_occurrences WHERE kind='outage' AND ended_at IS NULL";
    assert_eq!(stored(&w, open), 1);
    let returned = Instant::now();
    failing("return");
    let reset = "SELECT COUNT(*) FROM workspace_readings WHERE resumed_at=observed_at";
    assert_eq!(stored(&w, reset), 2);
    sustain(returned, 3, failing, || stored(&w, open) == 0);
    assert_eq!(w.show()["occurrences"]["began"], 1);
    // A key that another author already holds leaves the next outage recorded and untold, and
    // neither the clock nor the reporter's next report fails on it.
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.busy_timeout(Duration::from_secs(10)).unwrap();
    db.execute("INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest) SELECT 'duty-occurrence-3-controller',thread,'worker-a',body,recorded_at,source,digest FROM workspace_comments WHERE id='redirect'", []).unwrap();
    until("the second outage is recorded", 20, || {
        w.show()["occurrences"]["outages"] == 2
    });
    let view = w.show();
    let outage = &view["conditions"][0]["occurrence"];
    assert_eq!(outage["state"], "reporter silent · waiting");
    assert_eq!(view["conditions"][1]["occurrence"]["id"], active);
    assert_eq!(view["occurrences"]["outages_told"], 1);
    // This transaction rechecks the held key both before and after the new readings.
    let after = report("report-after", &["attention"]);
    assert_eq!(after["result"]["removed"], json!(["second"]));
    let ended = format!(
        "SELECT COUNT(*) FROM workspace_occurrences WHERE id={active}
        AND subject='second' AND ended_at IS NOT NULL"
    );
    assert_eq!(stored(&w, &ended), 1, "the omitted subject stayed open");
    let view = w.show();
    assert_eq!(view["occurrences"]["began"], 2);
    assert_eq!(view["occurrences"]["untold"], 2);
    assert_eq!(view["occurrences"]["open"], 1);
    assert_eq!(notices(), [post]);
}
#[test]
fn silence_does_not_count_toward_the_time_a_condition_stays_unknown() {
    let mut w = Workspace::new();
    main(&w);
    let mut report = json!({"operation":"observe","valid_seconds":1,"unknown_seconds":4,"settle_seconds":0,"readings":[
        {"subject":"probe","level":"unknown","summary":""}]});
    w.apply("first", "worker-a", report.clone());
    // Force Outage.tla's Return before Tick. Only the returning transaction
    // can notice and announce the silence before overwriting the last reading.
    w.stop();
    age_first_report(&w, 7, [1, 4, 0]);
    report["valid_seconds"] = json!(30);
    let path = super::requests::write(w.directory.path(), "back", "worker-a", report.clone());
    let mut back = Command::new(env!("CARGO_BIN_EXE_ac"));
    back.args(["workspace", "admin-apply"])
        .arg(&w.store)
        .arg(path);
    let receipt = super::success(back.output().unwrap());
    assert_eq!(receipt["result"]["readings"], 1);
    assert_eq!(receipt["result"]["occurrences"]["open"], json!([]));
    w.start();
    assert_eq!(posts_by(&w, "controller").len(), 1);
    let round = std::cell::Cell::new(0);
    until("the condition begins", 30, || {
        round.set(round.get() + 1);
        let key = format!("steady-{}", round.get());
        w.apply(&key, "worker-a", report.clone());
        w.show()["occurrences"]["began"] != 0
    });
    let age = "SELECT CAST(ROUND((julianday(began_at)-julianday(resumed_at))*86400000) AS INTEGER) FROM workspace_occurrences JOIN workspace_readings USING(source,subject) WHERE kind='condition'";
    assert!(stored(&w, age) >= 4000);
    assert_eq!(w.show()["conditions"][0]["occurrence"]["cause"], "unknown");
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
    w.reject("hidden-subject","worker-a",json!({"operation":"observe","valid_seconds":600,"readings":[{"subject":"new\u{202e}","level":"ok","summary":""}]}));
    let count = |filter: &str| {
        stored(
            &w,
            &format!("SELECT COUNT(*) FROM workspace_occurrences WHERE {filter}"),
        )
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
