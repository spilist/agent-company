use super::*;

#[test]
fn only_the_oldest_live_occurrence_requests_a_worker_and_handoff_is_rechecked() {
    assigned(false, "main");
}

#[test]
fn a_returning_repair_can_join_one_live_retry_without_reopening_its_old_report() {
    assigned(true, "main");
}

#[test]
fn a_replaced_main_inherits_the_one_repair_request_and_can_restart_its_worker() {
    assigned(false, "successor");
}

fn assigned(returned: bool, main: &str) {
    use crate::workspace::{store, worker::resume};
    let repo = Repo::new();
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::write(root.join("report-commit-fixture"), "").unwrap();
    let apply = |actor: &str, key: &str, command: Value| {
        let request =
            serde_json::from_value(json!({"actor":actor,"key":key,"command":command})).unwrap();
        store::apply(root, &request, "authenticated_workspace")
            .unwrap_or_else(|e| panic!("{key} {e}"));
    };
    for session in ["main", "successor", "worker", "fixer"] {
        apply(
            "commander",
            &format!("register-{session}"),
            json!({"operation":"register","session":session,"engine":"codex","provider_session":session,"label":session}),
        );
    }
    apply(
        "commander",
        "intent",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"Queue repairs.","session":null}),
    );
    let db = crate::storage::database(&root.join("journal.sqlite3")).unwrap();
    let digest: String = db
        .query_row(
            "SELECT digest FROM workspace_comments WHERE id='intent'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let source = json!({"session":"ac.workspace","event":"intent","snapshot":digest});
    apply(
        "commander",
        "grant-worker",
        json!({"operation":"grant","session":"worker","scope":{"kind":"company"},"capabilities":["work"],"source":source,"reason":"Fixture work"}),
    );
    apply(
        "commander",
        "main-seat",
        json!({"operation":"commission","role":"main","sessions":["main","successor"],"scope":{"kind":"company"},"capabilities":["manage"],"source":source,"reason":"fixture"}),
    );
    apply(
        "commander",
        "bind",
        json!({"operation":"bind","commission":"main-seat","generation":0,"session":"main","reason":"fixture","evidence":[{"reference":"fixture","observation":"active"}]}),
    );
    db.execute_batch(
        "CREATE TABLE landing_progress(task TEXT PRIMARY KEY,report TEXT,status TEXT);
        CREATE TABLE landing_install_fence(task TEXT PRIMARY KEY,report TEXT,merged_commit TEXT);",
    )
    .unwrap();
    checks::prepare_turns(&db).unwrap();
    checks::prepare(&db).unwrap();
    let site = repo.site(OUTPUT).unwrap();
    for n in 1..=3 {
        let work = Work {
            task: format!("ws-open-{n}-task"),
            report: format!("ws-report-{n}"),
            commit: repo.base.clone(),
        };
        apply(
            "commander",
            &format!("open-{n}"),
            json!({"operation":"open","title":"Fix","body":"Test","requirements":"Deliver","session":"worker","consumer":"commander"}),
        );
        let expected =
            |generation: u64| json!({"mission_revision":1,"revision":1,"generation":generation});
        apply(
            "worker",
            &format!("take-{n}"),
            json!({"operation":"take","task":work.task,"expected":expected(0)}),
        );
        apply(
            "worker",
            &format!("report-{n}"),
            json!({"operation":"report","task":work.task,"sortie":format!("ws-take-{n}"),"expected":expected(1),
            "commit":work.commit,"summary":"Ready","gate":{"status":"pass","observation":"Local verification passed"},
            "evidence":[{"reference":"ac:queue","observation":"routine"}]}),
        );
        if n == 3 {
            continue;
        }
        let failure = Failure {
            work: work.clone(),
            run: n,
            attempt: 1,
            site: site.clone(),
            job: n + 100,
            base: repo.base.clone(),
            head: repo.other.clone(),
        };
        db.execute(
            "INSERT INTO landing_progress(task,report,status,failure) VALUES(?1,?2,'retry',?3)",
            params![
                work.task,
                work.report,
                serde_json::to_string(&failure).unwrap()
            ],
        )
        .unwrap();
    }
    let scan = |actor: &str| {
        let nominations = common::Nominations::inspect(&db, repo.root.path()).unwrap();
        let tx = db.unchecked_transaction().unwrap();
        let mut holds = Vec::new();
        common::Offers::prepare(&tx, root, actor, &nominations, &[], &mut holds).unwrap();
        assert!(holds.is_empty(), "{holds:?}");
        tx.commit().unwrap();
    };
    for _ in 0..3 {
        scan("main");
    }
    let poll = || scan(main);
    let count = || {
        db.query_row(
            "SELECT count(*) FROM workspace_comments WHERE id LIKE 'repair-%'",
            [],
            |r| r.get::<_, i64>(0),
        )
        .unwrap()
    };
    assert_eq!(count(), 1);
    let valid = |n| {
        let task = format!("ws-open-{n}-task");
        let report = format!("ws-report-{n}");
        resume::valid_trigger(&db, &task, &report, &repair_key(&task, &report)).unwrap()
    };
    assert!(valid(1));
    assert!(!valid(2));
    if main != "main" {
        apply(
            "commander",
            "rebind",
            json!({"operation":"bind","commission":"main-seat","generation":1,"session":main,"reason":"fixture","evidence":[{"reference":"fixture","observation":"replaced"}]}),
        );
        for _ in 0..2 {
            poll();
        }
        assert_eq!(count(), 1);
        assert!(valid(1));
        assert!(!valid(2));
    }
    db.execute(
        "UPDATE landing_progress SET remedy='fix' WHERE report='ws-report-1'",
        [],
    )
    .unwrap();
    assert!(!valid(1));
    db.execute(
        "UPDATE landing_progress SET remedy=NULL WHERE report='ws-report-1'",
        [],
    )
    .unwrap();
    let generation: i64 = db
        .query_row(
            "SELECT generation FROM workspace_threads WHERE id='ws-open-1-task'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    apply(
        main,
        "fixer-assign",
        json!({"operation":"assign","thread":"ws-open-1-task","session":"fixer","reason":"Repair the failed test","generation":generation,
        "expected":{"revision":1,"mission_revision":1,"generation":1},
        "resume_report":"ws-report-1","resume_trigger":repair_key("ws-open-1-task","ws-report-1")}),
    );
    poll();
    assert_eq!(count(), 1);
    apply(
        "commander",
        "grant-fixer",
        json!({"operation":"grant","session":"fixer","scope":{"kind":"company"},"capabilities":["work"],"source":source,"reason":"Repair"}),
    );
    apply(
        "fixer",
        "fixer-take",
        json!({"operation":"take","task":"ws-open-1-task","expected":{"mission_revision":1,"revision":2,"generation":1}}),
    );
    poll();
    assert_eq!(count(), 1);
    if returned {
        apply(
            "fixer",
            "fixed",
            json!({"operation":"report","task":"ws-open-1-task","sortie":"ws-fixer-take","expected":{"mission_revision":1,"revision":2,"generation":2},
            "commit":repo.fix,"summary":"Repair","gate":{"status":"pass","observation":"Local verification passed"},
            "evidence":[{"reference":"ac:queue","observation":"routine"}]}),
        );
        let waiter = Work {
            task: "ws-open-3-task".into(),
            report: "ws-report-3".into(),
            commit: repo.base.clone(),
        };
        let repair = Work {
            task: "ws-open-1-task".into(),
            report: "ws-fixed".into(),
            commit: repo.fix.clone(),
        };
        assert_eq!(
            next(&repo, &db, &[waiter, repair.clone()]).report,
            repair.report
        );
        let joined: Vec<String> = db
            .prepare("SELECT report FROM landing_progress WHERE remedy='ws-fixed'")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(joined, ["ws-report-2"]);
        assert_eq!(count(), 1);
        return;
    }
    apply(
        "fixer",
        "fixer-wait",
        json!({"operation":"wait","task":"ws-open-1-task","expected":{"mission_revision":1,"revision":2,"generation":2},"sortie":"ws-fixer-take","reason":"Needs help","resume_when":"New evidence is available","uncertain":false}),
    );
    poll();
    assert_eq!(count(), 2);
    assert!(valid(2));
    assert_eq!(
        status(
            &db,
            &Work {
                task: "ws-open-1-task".into(),
                report: "ws-report-1".into(),
                commit: repo.base.clone()
            }
        ),
        "retry"
    );
    apply(
        "worker",
        &repair_key("ws-open-3-task", "ws-report-3"),
        json!({"operation":"comment","thread":"ws-open-3-task","body":"Repair it."}),
    );
    assert!(!valid(3));
}

#[test]
fn a_matching_failure_after_nomination_joins_the_parked_fix_and_reopens_on_its_installation() {
    let repo = Repo::new();
    let db = open(&repo);
    let path = repo.root.path();
    let site = repo.site(OUTPUT).unwrap();
    let a = failed(&db, &repo, "a", &site, 1, true);
    let b = failed(&db, &repo, "b", &site, 2, false);
    let old = deliver(&db, "waiter", &repo.other);
    let fix = deliver(&db, "fix", &repo.fix);
    let choices = [old.clone(), fix.clone()];
    assert_eq!(next(&repo, &db, &choices).report, fix.report);
    checks::yield_lane(&db, &fix).unwrap();
    let c = failed(&db, &repo, "c", &site, 3, false);
    let other = repo.site(&OUTPUT.replace("unknown", "other")).unwrap();
    let unrelated = failed(&db, &repo, "unrelated", &other, 4, true);
    assert!(common::trigger(&db, &c.task, &c.report).unwrap());
    drop(db);
    let db = open(&repo);
    for _ in 0..2 {
        assert_eq!(next(&repo, &db, &choices).report, old.report);
    }
    assert!(!common::trigger(&db, &c.task, &c.report).unwrap());
    let requested: i64 = db
        .query_row(
            "SELECT count(*) FROM workspace_comments WHERE id=?1",
            [repair_key(&c.task, &c.report)],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(requested, 0);
    assert!(common::trigger(&db, &unrelated.task, &unrelated.report).unwrap());
    let done = json!({"action":"done","reported":repo.fix,"base":repo.base,"installed":repo.fix});
    db.execute(
        "INSERT INTO landing_install_fence VALUES(?1,?2,?3)",
        params![fix.task, fix.report, repo.fix],
    )
    .unwrap();
    common::installed(
        &db,
        &common::confirm(&db, path, &fix, &done).unwrap(),
        &fix,
        &done,
    )
    .unwrap();
    for work in [&a, &b, &c] {
        assert_eq!(status(&db, work), "active", "{}", work.report);
    }
    assert_eq!(status(&db, &unrelated), "retry");
}
