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
    commit: String,
}

impl Fixture {
    fn apply(&self, actor: &str, key: &str, command: Value) -> Result<Value> {
        let request =
            serde_json::from_value(json!({"actor":actor,"key":key,"command":command})).unwrap();
        store::apply(&self.root, &request, "authenticated_workspace")
    }

    fn new(consumer: &str) -> Self {
        Self::reporting(consumer, COMMIT)
    }

    fn reporting(consumer: &str, commit: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_owned();
        std::fs::write(root.join("report-commit-fixture"), "").unwrap();
        let db = storage::database(&root.join("journal.sqlite3")).unwrap();
        let mut f = Self {
            _dir: dir,
            root,
            db,
            report: String::new(),
            commit: commit.into(),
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
        f.apply("worker-a", "report-a", json!({"operation":"report","task":TASK,"expected":expected(&task(&f.db)),"sortie":sortie,"summary":"Done","evidence":[{"reference":"fixture","observation":"Committed"}],"commit":commit})).unwrap();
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
            commit: self.commit.clone(),
        }
    }

    fn sweep(&self, holders: Option<&Holders>) -> Vec<String> {
        let reaches = observe(&self.db, None, holders, &|_| None).unwrap();
        run(&self.db, &self.root, "main", None, holders, &reaches).unwrap()
    }

    fn sweep_in(&self, checkout: &std::path::Path) -> Vec<String> {
        let checkout = checkout.to_owned();
        let reaches = observe(&self.db, None, NEVER, &move |_| Some(checkout.clone())).unwrap();
        run(&self.db, &self.root, "main", None, NEVER, &reaches).unwrap()
    }

    fn phase(&self) -> String {
        task(&self.db)["state"]["phase"]
            .as_str()
            .unwrap()
            .to_owned()
    }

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
        self.age_comment(&resume::repair_key(TASK, &self.report), seconds);
    }

    fn age_comment(&self, key: &str, seconds: i64) {
        let count=self.db
            .execute(
                "UPDATE workspace_comments SET recorded_at=strftime('%Y-%m-%dT%H:%M:%fZ','now',?2) WHERE id=?1",
                params![key, format!("{} seconds", -seconds)],
            )
            .unwrap();
        assert_eq!(count, 1, "missing notice");
    }
}

const NEVER: Option<&Holders> = Some(&[]);

#[test]
fn an_unresumed_repair_returns_to_ready_with_its_checkpoint_and_a_member_takes_it() {
    let f = Fixture::new("main");
    assert!(f.sweep(NEVER).is_empty());
    assert_eq!(f.phase(), "reported");
    f.request_repair(0);
    f.sweep(NEVER);
    assert_eq!(f.phase(), "reported");
    f.age(-600);
    f.sweep(NEVER);
    assert_eq!(f.phase(), "reported", "clock rollback");
    f.age(290);
    f.sweep(NEVER);
    assert_eq!(f.phase(), "reported", "inside the grace");
    f.age(310);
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
    let automatic = format!("{}7", resume::prefix(TASK));
    let holders: [Vec<resume::HeldSince>; 3] = [
        vec![(automatic, None, None)],
        vec![("cron-other".into(), Some(TASK.into()), None)],
        vec![("worker-a".into(), None, None)],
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
    f.db.execute(
        "UPDATE workspace_threads SET session='worker-a', route_role=NULL WHERE target_key=?1",
        [format!("task:{TASK}")],
    )
    .unwrap();
    f.age(3610);
    f.sweep(Some(&holders[0]));
    assert_eq!(
        f.phase(),
        "reported",
        "a starting resume is never displaced"
    );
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
    assert!(summary.contains("1시간 동안"), "{summary}");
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
        f.db.prepare("SELECT id FROM workspace_comments WHERE thread=?1 AND (id LIKE 'repair-%' OR id LIKE 'landing-limit-%')")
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
    f.age_comment(&ids[0], 310);
    let elsewhere = [("cron-x".to_owned(), Some("ws-other-task".to_owned()), None)];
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
        summary.contains("origin에 있는지 확인하지 못했습니다: 이 저장소의 체크아웃이 없습니다"),
        "{summary}"
    );
    assert!(summary.contains("5분 동안"), "{summary}");
}

#[test]
fn an_abandoned_automatic_resume_holds_three_hours_then_reopens() {
    let f = Fixture::new("main");
    f.request_repair(10790);
    let automatic = [(format!("{}3", resume::prefix(TASK)), None, None)];
    f.sweep(Some(&automatic));
    assert_eq!(f.phase(), "reported");
    f.sweep(None);
    assert_eq!(
        f.phase(),
        "reported",
        "unread holders wait like a starting resume"
    );
    f.age(10810);
    assert!(f.sweep(Some(&automatic)).is_empty());
    assert_eq!(f.phase(), "ready");
    let handed = task(&f.db);
    let summary = handed["assessments"].as_array().unwrap().last().unwrap()["summary"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(summary.contains("3시간 동안"), "{summary}");
}

#[test]
fn a_restart_that_just_began_is_not_displaced_however_old_the_request() {
    let f = Fixture::new("main");
    f.request_repair(10799);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let name = format!("{}9", resume::prefix(TASK));
    let began = |ago: i64| [(name.clone(), Some(TASK.to_owned()), Some(now - ago))];
    f.age(10801);
    let fresh = began(1);
    assert!(f.sweep(Some(&fresh)).is_empty());
    assert_eq!(f.phase(), "reported", "started 1 s ago");
    let edge = began(290);
    f.sweep(Some(&edge));
    assert_eq!(f.phase(), "reported", "started 290 s ago");
    let unrecorded = [(name.clone(), None, None)];
    let stale = began(310);
    f.sweep(Some(&stale));
    assert_eq!(
        f.phase(),
        "ready",
        "started 310 s ago and still not assigned"
    );
    let g = Fixture::new("main");
    g.request_repair(10801);
    g.sweep(Some(&unrecorded));
    assert_eq!(g.phase(), "ready", "an unrecorded start is not recent");
    let future = Fixture::new("main");
    future.request_repair(10801);
    future.sweep(Some(&began(-3600)));
    assert_eq!(
        future.phase(),
        "ready",
        "a start an hour ahead is a bad record"
    );
    let h = Fixture::new("main");
    h.request_repair(10801);
    h.sweep(Some(&[(
        "worker-a".to_owned(),
        Some(TASK.to_owned()),
        Some(now),
    )]));
    assert_eq!(h.phase(), "ready", "only an automatic restart defers it");
}

#[test]
fn a_rotated_main_does_not_restate_a_spent_bound() {
    let f = Fixture::new("main");
    repair::limit_comment(&f.db, &f.root, "main", &f.work(), "first".into()).unwrap();
    repair::limit_comment(&f.db, &f.root, "successor", &f.work(), "again".into()).unwrap();
    let bodies: Vec<String> =
        f.db.prepare("SELECT body FROM workspace_comments WHERE id LIKE 'landing-limit-%'")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|body| body.unwrap())
            .collect();
    assert_eq!(bodies, ["first"]);
}

#[test]
fn the_final_holder_read_holds_the_launch_lock_and_spares_a_fresh_restart() {
    let mut f = Fixture::new("main");
    f.request_repair(10801);
    let reaches = observe(&f.db, None, NEVER, &|_| None).unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let fresh = vec![(
        format!("{}7", resume::prefix(TASK)),
        Some(TASK.to_owned()),
        Some(now),
    )];
    let root = f.root.clone();
    let checked = std::cell::Cell::new(false);
    let read = |_: &mut Vec<String>| {
        let probe = std::fs::File::create(root.join("worker-launch.lock")).unwrap();
        assert!(
            probe.try_lock().is_err(),
            "handoff must hold the worker launch lock while reading final holders"
        );
        checked.set(true);
        Some(fresh.clone())
    };
    let reasons =
        settle_under_launch_lock(&f.root, &mut f.db, "main", None, &reaches, &read).unwrap();
    assert!(reasons.is_empty(), "{reasons:?}");
    assert!(checked.get(), "the final holder read ran");
    assert_eq!(
        f.phase(),
        "reported",
        "a fresh automatic restart seen under the launch lock is not displaced"
    );
    let probe = std::fs::File::create(f.root.join("worker-launch.lock")).unwrap();
    assert!(
        probe.try_lock().is_ok(),
        "the handoff releases the launch lock after the decision"
    );
}

#[path = "handoff_ref_tests.rs"]
mod refs;

#[test]
fn legacy_retry_without_a_request_gets_one_grace_period_and_keeps_available_evidence() {
    for review in [false, true] {
        let f = Fixture::new("main");
        let work = f.work();
        f.db.execute(
            "INSERT INTO landing_progress(task,report,status) VALUES(?1,?2,'retry')",
            params![TASK, f.report],
        )
        .unwrap();
        let observed = json!({"review":"blocker","review_detail":"historical blocker"});
        if review {
            repair::review_comment(&f.db, &f.root, "main", &work, &observed).unwrap();
        }
        let mut stale = f.work();
        stale.report.push_str("-other");
        repair::review_comment(&f.db, &f.root, "main", &stale, &observed).unwrap();
        let reconcile = || repair::progress(&f.db, &f.root, "main", &work).unwrap();
        assert_eq!(reconcile().as_deref(), Some("retry"));
        f.sweep(NEVER);
        assert_eq!(f.phase(), "reported");
        f.age_comment(&repair::limit_key(TASK, &f.report), 310);
        reconcile();
        assert!(f.sweep(NEVER).is_empty());
        assert_eq!(f.phase(), "ready");
        let handed = task(&f.db);
        let summary = handed["assessments"][0]["summary"].as_str().unwrap();
        assert!(summary.contains(COMMIT));
        assert_eq!(summary.contains("landing-review-"), review, "{summary}");
    }
}
