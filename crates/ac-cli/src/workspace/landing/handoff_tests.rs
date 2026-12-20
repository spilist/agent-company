use super::*;
use crate::workspace::store;
use serde_json::json;

const COMMIT: &str = "4444444444444444444444444444444444444444";
const TASK: &str = "ws-open-task";

fn task(db: &Connection) -> Value {
    let doc: String = db
        .query_row("SELECT document FROM tasks WHERE id=?1", [TASK], |r| {
            r.get(0)
        })
        .unwrap();
    serde_json::from_str(&doc).unwrap()
}

fn expected(task: &Value) -> Value {
    json!({"mission_revision":task["revisions"].as_array().unwrap().last().unwrap()["mission_revision"],
        "revision":task["state"]["revision"],"generation":task["state"]["generation"]})
}

struct Fixture {
    _dir: tempfile::TempDir,
    root: std::path::PathBuf,
    db: Connection,
    report: String,
}

impl Fixture {
    fn apply(&self, actor: &str, key: &str, command: Value) -> Result<Value> {
        let request =
            serde_json::from_value(json!({"actor":actor,"key":key,"command":command})).unwrap();
        store::apply(&self.root, &request, "authenticated_workspace")
    }

    /// A delivered report of a task judged by `consumer`, its conversation routed to the main role.
    fn new(consumer: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_owned();
        // The report's commit is a fixture, not a checkout object.
        std::fs::write(root.join("report-commit-fixture"), "").unwrap();
        let db = storage::database(&root.join("journal.sqlite3")).unwrap();
        let mut f = Self {
            _dir: dir,
            root,
            db,
            report: String::new(),
        };
        for session in ["main", "worker-a", "worker-b"] {
            f.apply("commander", &format!("reg-{session}"), json!({"operation":"register","session":session,"engine":"codex","provider_session":session,"label":session})).unwrap();
        }
        f.apply("commander", "open", json!({"operation":"open","title":"Repair","body":"Check","requirements":"Check","session":"main","consumer":consumer})).unwrap();
        let snapshot: String =
            f.db.query_row(
                "SELECT digest FROM workspace_comments WHERE id='open'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let source = json!({"session":"ac.workspace","event":"open","snapshot":snapshot});
        f.apply("commander", "main", json!({"operation":"commission","role":"main","sessions":["main"],"scope":{"kind":"company"},"capabilities":["manage","assess"],"source":source,"reason":"Fixture"})).unwrap();
        f.apply("commander", "bind", json!({"operation":"bind","commission":"main","generation":0,"session":"main","reason":"Fixture","evidence":[{"reference":"fixture","observation":"Registered"}]})).unwrap();
        for session in ["worker-a", "worker-b"] {
            f.apply("commander", &format!("grant-{session}"), json!({"operation":"grant","session":session,"scope":{"kind":"company"},"capabilities":["work"],"source":source,"reason":"Standing member"})).unwrap();
        }
        // Work routed to the main role, as a standing member finds it.
        f.db.execute(
            "UPDATE workspace_threads SET route_role='main' WHERE target_key=?1",
            [format!("task:{TASK}")],
        )
        .unwrap();
        let taken = f
            .apply(
                "worker-a",
                "take-a",
                json!({"operation":"take","task":TASK,"expected":expected(&task(&f.db))}),
            )
            .unwrap();
        let sortie = taken["result"]["key"].as_str().unwrap().to_owned();
        f.apply("worker-a", "report-a", json!({"operation":"report","task":TASK,"expected":expected(&task(&f.db)),"sortie":sortie,"summary":"Done","evidence":[{"reference":"fixture","observation":"Committed"}],"commit":COMMIT})).unwrap();
        f.report = task(&f.db)["latest_report"].as_str().unwrap().to_owned();
        f.db.execute_batch(
            "CREATE TABLE landing_progress(task TEXT PRIMARY KEY, report TEXT NOT NULL, status TEXT NOT NULL, review_commit TEXT, review_receipt TEXT) STRICT;
             CREATE TABLE landing_queue_attempt(task TEXT PRIMARY KEY, report TEXT NOT NULL) STRICT;
             CREATE TABLE landing_install_fence(task TEXT PRIMARY KEY, report TEXT NOT NULL, merged_commit TEXT NOT NULL) STRICT;",
        )
        .unwrap();
        f
    }

    fn work(&self) -> Work {
        Work {
            task: TASK.into(),
            report: self.report.clone(),
            commit: COMMIT.into(),
        }
    }

    fn sweep(&self, holders: Option<&Holders>) -> Vec<String> {
        run(&self.db, &self.root, "main", None, holders).unwrap()
    }

    fn phase(&self) -> String {
        task(&self.db)["state"]["phase"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    /// The queue's repair request, made `seconds` ago, and landing's retry of the report.
    fn request_repair(&self, seconds: i64) {
        repair::comment(
            &self.db,
            &self.root,
            "main",
            &self.work(),
            "보고의 PR이 충돌합니다. 이전 커밋: 4444".into(),
        )
        .unwrap();
        self.db
            .execute(
                "INSERT INTO landing_progress(task,report,status) VALUES(?1,?2,'retry') ON CONFLICT(task) DO NOTHING",
                params![TASK, self.report],
            )
            .unwrap();
        self.age(seconds);
    }

    fn age(&self, seconds: i64) {
        self.db
            .execute(
                "UPDATE workspace_comments SET recorded_at=strftime('%Y-%m-%dT%H:%M:%fZ','now',?2) WHERE id=?1",
                params![resume::repair_key(TASK, &self.report), format!("{} seconds", -seconds)],
            )
            .unwrap();
    }
}

const NEVER: Option<&Holders> = Some(&[]);

/// A report the queue sent back for repair, with nobody resuming it, returns to ready by main's
/// rejection once the grace has passed and a standing member can take it from the checkpoint.
#[test]
fn an_unresumed_repair_returns_to_ready_with_its_checkpoint_and_a_member_takes_it() {
    let f = Fixture::new("main");
    // No repair requested yet: a reported task waits for landing.
    assert!(f.sweep(NEVER).is_empty());
    assert_eq!(f.phase(), "reported");
    // A fresh request is still the original worker's to resume.
    f.request_repair(0);
    f.sweep(NEVER);
    assert_eq!(f.phase(), "reported");
    // A request stamped ahead of the clock (a rollback) counts as just made.
    f.age(-600);
    f.sweep(NEVER);
    assert_eq!(f.phase(), "reported", "clock rollback");
    f.age(290);
    f.sweep(NEVER);
    assert_eq!(f.phase(), "reported", "inside the grace");
    f.age(310);
    // Each claim landing or a resume still holds keeps the task reported.
    for (fault, undo) in [
        (
            "INSERT INTO landing_queue_attempt VALUES('ws-open-task','x')",
            "DELETE FROM landing_queue_attempt",
        ),
        (
            "INSERT INTO landing_install_fence VALUES('ws-open-task','x','y')",
            "DELETE FROM landing_install_fence",
        ),
        (
            "UPDATE landing_progress SET status='active'",
            "UPDATE landing_progress SET status='retry'",
        ),
    ] {
        f.db.execute_batch(fault).unwrap();
        f.sweep(NEVER);
        assert_eq!(f.phase(), "reported", "{fault}");
        f.db.execute_batch(undo).unwrap();
    }
    // A worker that may still be on the task gets an hour: an automatic resume named for it, a
    // slot whose record names it, the sortie owner's own slot, or holders that cannot be read.
    let automatic = format!("{}7", resume::prefix(TASK));
    let holders: [Vec<(String, Option<String>)>; 3] = [
        vec![(automatic, None)],
        vec![("cron-other".into(), Some(TASK.into()))],
        vec![("worker-a".into(), None)],
    ];
    for holder in &holders {
        f.sweep(Some(holder));
        assert_eq!(f.phase(), "reported", "{holder:?}");
    }
    f.sweep(None);
    assert_eq!(f.phase(), "reported", "unread holders");
    f.age(3590);
    f.sweep(Some(&holders[2]));
    assert_eq!(f.phase(), "reported", "still inside the hour");
    // The reporting member kept the route; a member could not take it until it is main's again.
    f.db.execute(
        "UPDATE workspace_threads SET session='worker-a', route_role=NULL WHERE target_key=?1",
        [format!("task:{TASK}")],
    )
    .unwrap();
    // Past the hour a held slot is treated as abandoned.
    f.age(3610);
    let reasons = f.sweep(Some(&holders[2]));
    assert!(reasons.is_empty(), "{reasons:?}");
    let handed = task(&f.db);
    assert_eq!(handed["state"]["phase"], "ready");
    let verdict = handed["assessments"].as_array().unwrap().last().unwrap();
    assert_eq!(verdict["verdict"], "reject");
    assert_eq!(verdict["consumer"], "main");
    let summary = verdict["summary"].as_str().unwrap();
    assert!(
        summary.contains(&format!("체크포인트 커밋 {COMMIT}")),
        "{summary}"
    );
    assert!(
        summary.contains(&format!("git fetch origin {COMMIT}")),
        "{summary}"
    );
    assert!(summary.contains("보고의 PR이 충돌합니다"), "{summary}");
    assert_eq!(
        handed["reports"].as_array().unwrap().last().unwrap()["commit"],
        COMMIT
    );
    let (session, role): (String, Option<String>) =
        f.db.query_row(
            "SELECT session, route_role FROM workspace_threads WHERE target_key=?1",
            [format!("task:{TASK}")],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!((session.as_str(), role.as_deref()), ("main", Some("main")));
    // A second pass finds nothing reported and writes nothing.
    let count = || -> i64 {
        f.db.query_row(
            "SELECT count(*) FROM workspace_requests WHERE key LIKE 'landing-handoff-%'",
            [],
            |r| r.get(0),
        )
        .unwrap()
    };
    let before = count();
    assert!(f.sweep(NEVER).is_empty());
    assert_eq!(count(), before);
    // Another standing member takes the reopened task without main.
    let next = f
        .apply(
            "worker-b",
            "take-b",
            json!({"operation":"take","task":TASK,"expected":expected(&task(&f.db))}),
        )
        .unwrap();
    assert!(next["result"]["key"].is_string());
    assert_eq!(f.phase(), "running");
}

/// Main may not judge a task the commander judges, so the handoff is refused as a whole: the
/// route stays where it was, the task stays reported, and the pass says why.
#[test]
fn a_refused_handoff_changes_nothing_and_says_why() {
    let f = Fixture::new("commander");
    f.request_repair(310);
    f.db.execute(
        "UPDATE workspace_threads SET session='worker-a', route_role=NULL WHERE target_key=?1",
        [format!("task:{TASK}")],
    )
    .unwrap();
    let reasons = f.sweep(NEVER);
    assert_eq!(reasons.len(), 1, "{reasons:?}");
    assert!(
        reasons[0].starts_with("Repair handoff of report"),
        "{reasons:?}"
    );
    assert_eq!(f.phase(), "reported");
    let session: String =
        f.db.query_row(
            "SELECT session FROM workspace_threads WHERE target_key=?1",
            [format!("task:{TASK}")],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        session, "worker-a",
        "the route return rolled back with the refused reject"
    );
}

/// A report that finds its conflict bound spent gets no restart trigger, but it says so, and the
/// handoff reopens it like any other unresumed repair.
#[test]
fn a_spent_conflict_bound_is_said_and_reopened_for_a_member() {
    let f = Fixture::new("main");
    f.db.execute_batch(
        "CREATE TABLE landing_conflict_rounds(task TEXT PRIMARY KEY, rounds INTEGER NOT NULL) STRICT;
         CREATE TABLE landing_review_rounds(task TEXT PRIMARY KEY, rounds INTEGER NOT NULL) STRICT;
         INSERT INTO landing_conflict_rounds VALUES('ws-open-task', 3);",
    )
    .unwrap();
    super::super::step::retry(&f.db, &f.root, "main", &f.work(), &json!({"conflict":true}))
        .unwrap();
    let ids: Vec<String> =
        f.db.prepare("SELECT id FROM workspace_comments WHERE thread=?1 AND id LIKE 'repair-%'")
            .unwrap()
            .query_map([TASK], |r| r.get(0))
            .unwrap()
            .map(|id| id.unwrap())
            .collect();
    assert_eq!(
        ids,
        [repair::limit_key(TASK, &f.report)],
        "no restart trigger, one notice"
    );
    f.db.execute(
        "UPDATE workspace_comments SET recorded_at=strftime('%Y-%m-%dT%H:%M:%fZ','now','-310 seconds') WHERE id=?1",
        [&ids[0]],
    )
    .unwrap();
    // A slot held for some other task does not hold this one.
    let elsewhere = [("cron-x".to_owned(), Some("ws-other-task".to_owned()))];
    assert!(f.sweep(Some(&elsewhere)).is_empty());
    assert_eq!(f.phase(), "ready");
    let handed = task(&f.db);
    let summary = handed["assessments"].as_array().unwrap().last().unwrap()["summary"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(
        summary.contains("자동 충돌 재개 한도(3회)를 이미 썼습니다"),
        "{summary}"
    );
    assert!(
        summary.contains("git fetch origin worker/worker-a"),
        "{summary}"
    );
}
