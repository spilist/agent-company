use super::*;
use crate::workspace::landing::supervisor;
use std::{os::unix::fs::PermissionsExt, time::Instant};

fn select(db: &mut Connection, repo: &Repo, verified: &common::Nominations) -> Work {
    let root = repo.root.path();
    let tx = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .unwrap();
    let mut queue = supervisor::reports(&tx, Some("ac"), true, None, &mut Vec::new()).unwrap();
    let mut holds = Vec::new();
    let offers = common::Offers::prepare(&tx, root, "main", verified, &queue, &mut holds).unwrap();
    assert!(holds.is_empty(), "{holds:?}");
    checks::select(&tx, &mut queue, false, |w, _| {
        offers.priority(w, checks::Priority::Eligible(0))
    })
    .unwrap();
    let (_, chosen) = queue.remove(0);
    offers.claim(&tx, &chosen).unwrap();
    tx.commit().unwrap();
    chosen
}

fn delivered(repo: &Repo) -> (Connection, Work, Work) {
    let db = open(repo);
    let site = repo.site(OUTPUT).unwrap();
    failed(&db, repo, "a", &site, 1, true);
    failed(&db, repo, "b", &site, 2, false);
    let first = deliver(&db, "first", &repo.other);
    deliver(&db, "next", &repo.other);
    let fix = deliver(&db, "repair", &repo.fix);
    (db, first, fix)
}

#[test]
fn nomination_rechecks_the_report_gate_commit_retry_and_lane() {
    let repo = Repo::new();
    let (mut db, first, fix) = delivered(&repo);
    let verified = common::Nominations::inspect(&db, repo.root.path()).unwrap();
    for sql in [
        "UPDATE tasks SET document=json_set(document,'$.latest_report','replacement') WHERE id='task-repair'",
        "UPDATE tasks SET document=json_set(document,'$.reports[0].commit','new') WHERE id='task-repair'",
        "UPDATE workspace_report_gates SET status='fail' WHERE report='report-repair'",
        "UPDATE landing_progress SET status='done' WHERE task='task-b'",
        "UPDATE landing_progress SET failure=json_set(failure,'$.run',1) WHERE task='task-b'",
        "INSERT INTO landing_progress(task,report,status) VALUES('task-repair','report-repair','active')",
        "INSERT INTO landing_install_fence VALUES('task-first','report-first','reserved')",
        r#"INSERT INTO landing_checks VALUES('report-first','{"publishing":true}')"#,
    ] {
        let tx = db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .unwrap();
        assert_eq!(tx.execute(sql, []).unwrap(), 1);
        let mut queue = supervisor::reports(&tx, Some("ac"), true, None, &mut vec![]).unwrap();
        let offers = common::Offers::prepare(
            &tx,
            repo.root.path(),
            "main",
            &verified,
            &queue,
            &mut vec![],
        )
        .unwrap();
        assert!(
            matches!(
                offers.priority(&fix, checks::Priority::Eligible(0)),
                checks::Priority::Eligible(0)
            ),
            "{sql}"
        );
        if !sql.starts_with("INSERT INTO landing_") {
            checks::select(&tx, &mut queue, false, |w, _| {
                offers.priority(w, checks::Priority::Eligible(0))
            })
            .unwrap();
            assert_eq!(queue[0].1.report, first.report, "{sql}");
        }
        tx.rollback().unwrap();
    }
    assert_eq!(select(&mut db, &repo, &verified).report, fix.report);
}

#[test]
fn a_delayed_nomination_allows_an_unrelated_journal_write() {
    let Some(root) = std::env::var_os("AC_TEST_GIT_DELAY").map(std::path::PathBuf::from) else {
        let tmp = tempfile::tempdir().unwrap();
        let git = tmp.path().join("git");
        fs::write(
            &git,
            r#"#!/bin/sh
PATH=$AC_TEST_ORIGINAL_PATH
if test -f "$AC_TEST_GIT_DELAY/armed"; then
  echo "$2" >> "$AC_TEST_GIT_DELAY/calls"
  while ! test -f "$AC_TEST_GIT_DELAY/release"; do sleep 0.01; done
fi
exec git "$@"
"#,
        )
        .unwrap();
        fs::set_permissions(git, PermissionsExt::from_mode(0o755)).unwrap();
        let status = Command::new(std::env::current_exe().unwrap())
            .arg("a_delayed_nomination_allows_an_unrelated_journal_write")
            .env("AC_TEST_GIT_DELAY", tmp.path())
            .env("AC_TEST_ORIGINAL_PATH", std::env::var_os("PATH").unwrap())
            .env("PATH", tmp.path())
            .status()
            .unwrap();
        assert!(status.success());
        return;
    };
    let repo = Repo::new();
    let (mut db, _, fix) = delivered(&repo);
    let other = crate::storage::database(&repo.root.path().join("journal.sqlite3")).unwrap();
    other.busy_timeout(Duration::ZERO).unwrap();
    let calls = root.join("calls");
    let release = root.join("release");
    fs::write(root.join("armed"), "").unwrap();
    let writer = std::thread::spawn(move || {
        let until = Instant::now() + Duration::from_secs(10);
        while !calls.exists() {
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(1));
        }
        let written = other.execute("INSERT INTO journal(key) VALUES('unrelated-write')", []);
        fs::write(release, "").unwrap();
        written
    });
    let nominations = common::Nominations::inspect(&db, repo.root.path()).unwrap();
    assert_eq!(writer.join().unwrap().unwrap(), 1);
    assert_eq!(select(&mut db, &repo, &nominations).report, fix.report);
    let log = fs::read_to_string(root.join("calls")).unwrap();
    assert_eq!(log.lines().filter(|line| *line == "diff").count(), 2);
}

#[test]
fn an_installed_repair_still_needs_its_fence_after_comparison() {
    let repo = Repo::new();
    let (mut db, _, fix) = delivered(&repo);
    let verified = common::Nominations::inspect(&db, repo.root.path()).unwrap();
    assert_eq!(select(&mut db, &repo, &verified).report, fix.report);
    let result = json!({"action":"done","reported":repo.fix,"base":repo.base,"installed":repo.fix});
    db.execute(
        "INSERT INTO landing_install_fence VALUES(?1,?2,?3)",
        params![fix.task, fix.report, repo.fix],
    )
    .unwrap();
    let confirmed = common::confirm(&db, repo.root.path(), &fix, &result).unwrap();
    assert_eq!(confirmed.len(), 1);
    db.execute("DELETE FROM landing_install_fence", []).unwrap();
    common::installed(&db, &confirmed, &fix, &result).unwrap();
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM landing_progress WHERE status='retry'",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        2
    );
}
