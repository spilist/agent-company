use super::*;
use crate::{
    slots::line,
    workspace::{
        landing::{checks, common},
        worker::resume::repair_key,
    },
};
use rusqlite::{Connection, params};
use serde_json::json;
use std::fs;

const OUTPUT: &str = "test daemon::readable ... FAILED
---- daemon::readable stdout ----
thread 'daemon::readable' (4567) panicked at src/daemon/tests.rs:3:5:
assertion `left == right` failed
  left: unknown
 right: none
test result: FAILED. 10 passed; 1 failed; 2 ignored; 0 measured; 0 filtered out";

struct Repo {
    root: tempfile::TempDir,
    base: String,
    other: String,
    fix: String,
}

impl Repo {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let git = |args: &[&str]| line(root.path(), args).unwrap();
        git(&["init", "-qb", "main"]);
        git(&["config", "user.name", "Test"]);
        git(&["config", "user.email", "fixture"]);
        let source = root.path().join("vendor/overlord/src/daemon/tests.rs");
        fs::create_dir_all(source.parent().unwrap()).unwrap();
        let save = |line: &str, suffix: &str| {
            fs::write(
                &source,
                format!(
                    "#[test]\nfn readable() {{\n    assert_eq!({line}, expected);\n}}\n{suffix}\n"
                ),
            )
            .unwrap();
            git(&["add", "."]);
            git(&["commit", "-qm", "source"]);
            git(&["rev-parse", "HEAD"])
        };
        let base = save("sample()", "");
        git(&["update-ref", "refs/remotes/origin/main", &base]);
        let other = save("sample()", "fn other() {}");
        let fix = save("ready_sample()", "fn other() {}");
        Self {
            root,
            base,
            other,
            fix,
        }
    }

    fn site(&self, output: &str) -> Option<Site> {
        Site::parse(self.root.path(), &self.base, &self.base, output)
    }
}

#[test]
fn the_failing_step_must_belong_to_one_complete_current_attempt() {
    let head = "a".repeat(40);
    let run = json!({"head_sha":head,"id":42,"run_attempt":2});
    let names = ["plan", "docs", "web", "formal", "rust", "verify"];
    let jobs: Vec<_> = names.into_iter().enumerate().map(|(n,name)| {
        json!({"name":name,"id":n+1,"run_id":42,"run_attempt":2,"head_sha":head,
        "status":"completed","conclusion":if n>=4 { "failure" } else {"success"},
        "steps":[{"name":"Hooks, Rust tests and native observers","status":"completed","conclusion":"failure"}]})
    }).collect();
    let data = json!({"total_count":6,"jobs":jobs});
    assert_eq!(rust_job(&run, &data), Some((5, 2)));
    for (path, bad) in [
        ("/total_count", json!(7)),
        ("/jobs/4/run_attempt", json!(1)),
        ("/jobs/1/conclusion", json!("failure")),
        ("/jobs/4/steps/0/name", json!("Web packages")),
        ("/jobs/4/head_sha", json!("b".repeat(40))),
        ("/jobs/4/run_id", json!(43)),
    ] {
        let mut altered = data.clone();
        *altered.pointer_mut(path).unwrap() = bad;
        assert_eq!(rust_job(&run, &altered), None, "{path}");
    }
}

#[test]
fn distinguishes_other_assertions_runs_and_source_edits_without_saving_output() {
    let repo = Repo::new();
    let path = repo.root.path();
    let site = repo.site(OUTPUT).unwrap();
    let timestamped = OUTPUT
        .lines()
        .map(|l| format!("2026-12-19T22:39:33.123Z {l}"))
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(repo.site(&timestamped), Some(site.clone()));
    assert_ne!(
        repo.site(&OUTPUT.replace("unknown", "other")),
        Some(site.clone())
    );
    assert!(!serde_json::to_string(&site).unwrap().contains("unknown"));
    assert!(!site.changes(path, &repo.base, &repo.other));
    assert!(site.changes(path, &repo.base, &repo.fix));
    assert!(!site.changes(path, &repo.other, &repo.fix));
    let file = path.join("vendor/overlord/src/daemon/tests.rs");
    let fixed = fs::read_to_string(&file).unwrap();
    for wrong in [
        fixed.replace("expected", "different"),
        fixed.replace("#[test]", "#[test]\n#[ignore]"),
        fixed.replace("#[test]", "#[ignore]\n#[test]"),
        fixed.replace("assert_eq!(ready_sample(), expected);", ""),
    ] {
        fs::write(&file, wrong).unwrap();
        line(path, &["commit", "-qam", "discarded assertion"]).unwrap();
        let head = line(path, &["rev-parse", "HEAD"]).unwrap();
        assert!(!site.changes(path, &repo.base, &head));
    }
    fs::write(
        &file,
        "#[test]\nfn readable() {\n    let _ = 1;\n    assert_eq!(sample(), expected);\n}\nfn other() {}\n",
    )
    .unwrap();
    line(path, &["commit", "-qam", "moved assertion"]).unwrap();
    let moved = line(path, &["rev-parse", "HEAD"]).unwrap();
    assert!(
        !site.changes(path, &repo.base, &moved),
        "a moved assertion is not a change"
    );
    assert!(Site::parse(path, &repo.other, &repo.base, OUTPUT).is_none());
    for invalid in [
        format!("{OUTPUT}\n{OUTPUT}"),
        OUTPUT.replacen(
            "thread 'daemon::readable'",
            "thread 'daemon::readable' panicked at src/daemon/tests.rs:3:5:\nthread 'daemon::readable'",
            1,
        ),
        OUTPUT.replace("1 failed", "2 failed"),
        OUTPUT.replace("src/daemon", "../src/daemon"),
        OUTPUT.replace(":3:5", ":4:5"),
        OUTPUT.replace("daemon::readable", "daemon::other"),
        OUTPUT.replace("right:", ""),
    ] {
        assert!(repo.site(&invalid).is_none());
    }
}

fn open(repo: &Repo) -> Connection {
    let db = Connection::open(repo.root.path().join("journal.sqlite3")).unwrap();
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS journal(sequence INTEGER PRIMARY KEY,key TEXT UNIQUE);
         CREATE TABLE IF NOT EXISTS landing_progress(task TEXT PRIMARY KEY, report TEXT, status TEXT);
         CREATE TABLE IF NOT EXISTS landing_install_fence(task TEXT PRIMARY KEY, report TEXT, merged_commit TEXT);
         CREATE TABLE IF NOT EXISTS tasks(id TEXT PRIMARY KEY,document TEXT);
         CREATE TABLE IF NOT EXISTS missions(id TEXT PRIMARY KEY,document TEXT);
         INSERT OR IGNORE INTO missions VALUES('m','{}');
         CREATE TABLE IF NOT EXISTS workspace_report_gates(report TEXT PRIMARY KEY, status TEXT);
         CREATE TABLE IF NOT EXISTS workspace_threads(id TEXT PRIMARY KEY, session TEXT, generation INTEGER);
         CREATE TABLE IF NOT EXISTS workspace_comments(id TEXT PRIMARY KEY, thread TEXT, actor TEXT, source TEXT);
         CREATE TABLE IF NOT EXISTS workspace_requests(key TEXT PRIMARY KEY, request TEXT, receipt TEXT);"
    ).unwrap();
    checks::prepare_turns(&db).unwrap();
    checks::prepare(&db).unwrap();
    db
}

fn deliver(db: &Connection, name: &str, commit: &str) -> Work {
    let work = Work {
        task: format!("task-{name}"),
        report: format!("report-{name}"),
        commit: commit.into(),
    };
    let document = json!({"id":work.task,"mission":"m","repository":"ac","latest_report":work.report,
        "state":{"phase":"reported"},"reports":[{"id":work.report,"commit":commit,"outcome":"delivered",
        "evidence":[{"reference":"ac:queue","observation":"routine"}]}]});
    db.execute(
        "INSERT INTO tasks VALUES(?1,?2)",
        params![work.task, document.to_string()],
    )
    .unwrap();
    db.execute("INSERT INTO journal(key) VALUES(?1)", [&work.report])
        .unwrap();
    db.execute(
        "INSERT INTO workspace_report_gates VALUES(?1,'pass')",
        [&work.report],
    )
    .unwrap();
    work
}

fn failed(db: &Connection, repo: &Repo, name: &str, site: &Site, run: u64, leader: bool) -> Work {
    let work = deliver(db, name, &repo.base);
    checks::claim(db, &work).unwrap();
    let fact = Failure {
        work: work.clone(),
        run,
        attempt: 1,
        site: site.clone(),
        job: run + 100,
        base: repo.base.clone(),
        head: repo.other.clone(),
    };
    let observed = json!({"failure":fact,"action":"retry","ci":"failure"});
    checks::record(db, &work, &observed).unwrap();
    assert!(common::defer(db, &work, &observed).unwrap());
    db.execute(
        "UPDATE landing_progress SET status='retry' WHERE report=?1",
        [&work.report],
    )
    .unwrap();
    if leader {
        let key = repair_key(&work.task, &work.report);
        db.execute(
            "INSERT INTO workspace_comments VALUES(?1,?2,'commander','{}')",
            params![key, work.task],
        )
        .unwrap();
        let receipt = json!({"boundary":"authenticated_workspace","actor":"commander","key":key,"result":{"comment":key,"thread":work.task}});
        db.execute(
            "INSERT INTO workspace_requests(key,receipt) VALUES(?1,?2)",
            params![key, receipt.to_string()],
        )
        .unwrap();
    }
    work
}

fn next(repo: &Repo, db: &Connection, choices: &[Work]) -> Work {
    let mut candidates: Vec<_> = choices.iter().map(|w| (String::new(), w.clone())).collect();
    let path = repo.root.path();
    let mut holds = vec![];
    let verified = common::Nominations::inspect(db, path).unwrap();
    let tx = db.unchecked_transaction().unwrap();
    let offers =
        common::Offers::prepare(&tx, path, "main", &verified, &candidates, &mut holds).unwrap();
    assert!(holds.is_empty(), "{holds:?}");
    checks::select(&tx, &mut candidates, false, |w, _| {
        offers.priority(w, checks::Priority::Eligible(0))
    })
    .unwrap();
    let [(_, chosen)] = candidates.as_slice() else {
        panic!("one lane")
    };
    offers.claim(&tx, chosen).unwrap();
    tx.commit().unwrap();
    chosen.clone()
}

fn status(db: &Connection, work: &Work) -> String {
    db.query_row(
        "SELECT status FROM landing_progress WHERE task=?1 AND report=?2",
        [&work.task, &work.report],
        |r| r.get(0),
    )
    .unwrap()
}

#[test]
fn an_independent_repair_request_keeps_its_trigger() {
    let repo = Repo::new();
    let db = open(&repo);
    let site = repo.site(OUTPUT).unwrap();
    let work = failed(&db, &repo, "prior", &site, 1, true);
    let failure: String = db
        .query_row("SELECT failure FROM landing_progress", [], |r| r.get(0))
        .unwrap();
    let observed =
        json!({"ci":"failure","failure":serde_json::from_str::<Value>(&failure).unwrap()});
    db.execute(
        "UPDATE landing_progress SET status='active', failure=NULL",
        [],
    )
    .unwrap();
    assert!(!common::defer(&db, &work, &observed).unwrap());
    assert!(common::previous(&db, &work).unwrap());
    assert!(common::trigger(&db, &work.task, &work.report).unwrap());
    db.execute(
        "UPDATE workspace_requests SET receipt=json_set(receipt,'$.result.thread','other')",
        [],
    )
    .unwrap();
    assert!(!common::previous(&db, &work).unwrap());
}

#[test]
fn one_fix_inherits_the_original_position_through_restarts_and_only_installed_work_reopens_retries()
{
    let repo = Repo::new();
    let db = open(&repo);
    let path = repo.root.path();
    let site = repo.site(OUTPUT).unwrap();
    let a = failed(&db, &repo, "a", &site, 1, true);
    let b = failed(&db, &repo, "b", &site, 2, false);
    let stale = failed(&db, &repo, "stale", &site, 3, false);
    let different = failed(
        &db,
        &repo,
        "different",
        &repo.site(&OUTPUT.replace("unknown", "other")).unwrap(),
        4,
        true,
    );
    let mut waiting: Vec<_> = (0..11)
        .map(|n| deliver(&db, &n.to_string(), &repo.other))
        .collect();
    let holder = next(&repo, &db, &waiting);
    let fix = deliver(&db, "fix", &repo.fix);
    waiting.push(fix.clone());
    drop(db);
    let db = open(&repo);
    assert_eq!(next(&repo, &db, &waiting).report, holder.report);
    checks::reserve(&db, &holder, &json!({"ready":true})).unwrap();
    assert_eq!(next(&repo, &db, &waiting).report, holder.report);
    assert!(common::trigger(&db, &a.task, &a.report).unwrap());
    db.execute("DELETE FROM landing_install_fence", []).unwrap();
    checks::yield_lane(&db, &holder).unwrap();
    assert_eq!(next(&repo, &db, &waiting).report, fix.report);
    assert!(!common::trigger(&db, &a.task, &a.report).unwrap());
    drop(db);
    let db = open(&repo);
    let later = deliver(&db, "later", &repo.other);
    waiting.insert(0, later);
    assert_eq!(next(&repo, &db, &waiting).report, fix.report);
    db.execute(
        "UPDATE tasks SET document=json_set(document,'$.latest_report','new') WHERE id=?1",
        [&stale.task],
    )
    .unwrap();
    let mut done =
        json!({"action":"done","reported":repo.fix,"base":repo.base,"installed":repo.fix});
    common::installed(
        &db,
        &common::confirm(&db, path, &fix, &done).unwrap(),
        &fix,
        &done,
    )
    .unwrap();
    assert_eq!(status(&db, &a), "retry");
    db.execute(
        "INSERT INTO landing_install_fence VALUES(?1,?2,?3)",
        params![fix.task, fix.report, repo.fix],
    )
    .unwrap();
    for (key, value) in [
        ("action", "fence_install"),
        ("installed", repo.other.as_str()),
        ("base", repo.other.as_str()),
        ("reported", repo.other.as_str()),
    ] {
        let mut invalid = done.clone();
        invalid[key] = json!(value);
        common::installed(
            &db,
            &common::confirm(&db, path, &fix, &invalid).unwrap(),
            &fix,
            &invalid,
        )
        .unwrap();
        assert_eq!(status(&db, &a), "retry");
    }
    common::installed(
        &db,
        &common::confirm(&db, path, &fix, &done).unwrap(),
        &fix,
        &done,
    )
    .unwrap();
    checks::record(&db, &fix, &done).unwrap();
    db.execute("DELETE FROM landing_install_fence", []).unwrap();
    assert_eq!(status(&db, &a), "active");
    assert_eq!(status(&db, &b), "active");
    assert!(!common::trigger(&db, &a.task, &a.report).unwrap());
    assert!(common::previous(&db, &a).unwrap());
    assert!(!common::previous(&db, &b).unwrap());
    for work in [&stale, &different] {
        assert_eq!(status(&db, work), "retry");
    }
    waiting.retain(|w| w.report != fix.report);
    waiting.extend([b.clone(), a.clone()]);
    drop(db);
    let db = open(&repo);
    let mut order = vec![];
    while !waiting.is_empty() {
        let chosen = next(&repo, &db, &waiting);
        order.push(chosen.report.clone());
        waiting.retain(|w| w.report != chosen.report);
        done["reported"] = json!(chosen.commit);
        checks::record(&db, &chosen, &done).unwrap();
    }
    assert_eq!(&order[..2], &[a.report, b.report]);
    assert_eq!(order[2], "report-1");
    assert_eq!(order.last().unwrap(), "report-later");
}

#[test]
fn bounded_job_log_observation_degrades_to_the_ordinary_retry() {
    let repo = Repo::new();
    let root = repo.root.path();
    let executable = root.join("gh");
    std::os::unix::fs::symlink(crate::process_support::fixture_binary(), &executable).unwrap();
    let gh = GitHub {
        repository: REPO,
        executable: &executable,
    };
    let work = Work {
        task: "t".into(),
        report: "r".into(),
        commit: repo.base.clone(),
    };
    let facts = json!({"run_id":"9","failed_job":5,"attempt":1});
    let read = || {
        diagnose(
            &gh,
            root,
            &work,
            &repo.base,
            &repo.other,
            &repo.base,
            &facts,
        )
    };
    let log = root.join("job-log");
    assert!(read().is_none());
    fs::write(&log, OUTPUT).unwrap();
    let exact = read().unwrap();
    assert_eq!((exact.job, exact.run, exact.attempt), (5, 9, 1));
    assert_eq!(exact.site, repo.site(OUTPUT).unwrap());
    fs::write(&log, format!("{}\n{OUTPUT}", "x".repeat(4 << 20))).unwrap();
    assert!(read().is_none());
}

#[test]
fn a_replaced_fix_cannot_claim_a_second_priority_turn() {
    let repo = Repo::new();
    let db = open(&repo);
    let site = repo.site(OUTPUT).unwrap();
    let a = failed(&db, &repo, "a", &site, 1, true);
    failed(&db, &repo, "b", &site, 2, false);
    let old = deliver(&db, "waiter", &repo.other);
    let fix = deliver(&db, "fix", &repo.fix);
    assert_eq!(
        next(&repo, &db, &[old.clone(), fix.clone()]).report,
        fix.report
    );
    assert!(!common::trigger(&db, &a.task, &a.report).unwrap());
    checks::yield_lane(&db, &fix).unwrap();
    let replacement = deliver(&db, "replacement", &repo.fix);
    assert_eq!(
        next(&repo, &db, &[replacement, old.clone()]).report,
        old.report
    );
    assert!(common::trigger(&db, &a.task, &a.report).unwrap());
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
    next(&repo, &db, &choices);
    next(&repo, &db, &choices);
    assert!(!common::trigger(&db, &c.task, &c.report).unwrap());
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

#[path = "failure_owner_tests.rs"]
mod owner;

#[test]
fn one_run_seen_twice_is_one_observation_and_does_not_nominate_a_repair() {
    let repo = Repo::new();
    let db = open(&repo);
    let site = repo.site(OUTPUT).unwrap();
    failed(&db, &repo, "a", &site, 7, true);
    failed(&db, &repo, "b", &site, 7, false);
    let first = deliver(&db, "first", &repo.other);
    let fix = deliver(&db, "fix", &repo.fix);
    assert_eq!(next(&repo, &db, &[first.clone(), fix]).report, first.report);
}

#[path = "failure_scan_tests.rs"]
mod scan;
