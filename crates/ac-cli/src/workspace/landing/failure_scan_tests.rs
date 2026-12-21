use super::*;
use crate::workspace::landing::supervisor;
use std::time::Instant;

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

/// Git calls in a repository whose config includes a FIFO block until it is released.
struct Stall {
    root: std::path::PathBuf,
    offset: u64,
}

impl Stall {
    /// Runs `test` again in a child that traces Git; returns the stall only in that child.
    fn child(test: &str) -> Option<Self> {
        if let Some(root) = std::env::var_os("AC_TEST_GIT_STALL") {
            return Some(Self {
                root: root.into(),
                offset: 0,
            });
        }
        let tmp = tempfile::tempdir().unwrap();
        let status = Command::new(std::env::current_exe().unwrap())
            .arg(test)
            .env("AC_TEST_GIT_STALL", tmp.path())
            .env("GIT_TRACE", tmp.path().join("trace"))
            .status()
            .unwrap();
        assert!(status.success());
        None
    }

    fn arm(&mut self, repo: &Repo) {
        let fifo = self.root.join("fifo");
        assert!(
            Command::new("mkfifo")
                .arg(&fifo)
                .status()
                .unwrap()
                .success()
        );
        self.offset = fs::metadata(self.root.join("trace")).map_or(0, |m| m.len());
        let config = repo.root.path().join(".git/config");
        let mut text = fs::read_to_string(&config).unwrap();
        text.push_str(&format!("[include]\n\tpath = {}\n", fifo.display()));
        fs::write(config, text).unwrap();
    }

    /// Lets the blocked call finish and every later call proceed.
    fn release(root: &Path) {
        let fifo = root.join("fifo");
        let writer = fs::OpenOptions::new().write(true).open(&fifo).unwrap();
        fs::write(root.join("empty"), "").unwrap();
        fs::rename(root.join("empty"), &fifo).unwrap();
        drop(writer);
    }

    /// Git subcommands started since `arm`.
    fn calls(root: &Path, offset: u64) -> Vec<String> {
        let trace = fs::read(root.join("trace")).unwrap_or_default();
        String::from_utf8_lossy(&trace[offset as usize..])
            .lines()
            .filter_map(|line| {
                line.split_once("trace: built-in: git ")?
                    .1
                    .split(' ')
                    .next()
            })
            .map(str::to_owned)
            .collect()
    }
}

#[test]
fn a_delayed_nomination_allows_an_unrelated_journal_write() {
    let Some(mut stall) = Stall::child("a_delayed_nomination_allows_an_unrelated_journal_write")
    else {
        return;
    };
    let repo = Repo::new();
    let (mut db, _, fix) = delivered(&repo);
    let other = crate::storage::database(&repo.root.path().join("journal.sqlite3")).unwrap();
    other.busy_timeout(Duration::ZERO).unwrap();
    stall.arm(&repo);
    let (root, offset) = (stall.root.clone(), stall.offset);
    let writer = std::thread::spawn(move || {
        let until = Instant::now() + Duration::from_secs(10);
        while Stall::calls(&root, offset).is_empty() {
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(1));
        }
        let written = other.execute("INSERT INTO journal(key) VALUES('unrelated-write')", []);
        Stall::release(&root);
        written
    });
    let nominations = common::Nominations::inspect(&db, repo.root.path()).unwrap();
    assert_eq!(writer.join().unwrap().unwrap(), 1);
    assert_eq!(select(&mut db, &repo, &nominations).report, fix.report);
    let calls = Stall::calls(&stall.root, stall.offset);
    assert_eq!(
        calls.iter().filter(|call| *call == "diff").count(),
        2,
        "{calls:?}"
    );
}

#[test]
fn an_expired_scan_keeps_the_ordinary_order() {
    let Some(mut stall) = Stall::child("an_expired_scan_keeps_the_ordinary_order") else {
        return;
    };
    let repo = Repo::new();
    let (mut db, first, _) = delivered(&repo);
    stall.arm(&repo);
    let started = Instant::now();
    let nominations = common::Nominations::inspect(&db, repo.root.path()).unwrap();
    let elapsed = started.elapsed();
    assert!(elapsed >= Duration::from_secs(2), "{elapsed:?}");
    assert!(elapsed < Duration::from_secs(5), "{elapsed:?}");
    assert_eq!(Stall::calls(&stall.root, stall.offset), ["rev-parse"]);
    fs::write(stall.root.join("empty"), "").unwrap();
    fs::rename(stall.root.join("empty"), stall.root.join("fifo")).unwrap();
    assert_eq!(select(&mut db, &repo, &nominations).report, first.report);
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
