use super::{Workspace, run, wait, workspace};
use crate::upgrade_test::{fixture_link, installer};
use serde_json::json;
use std::{fs, path::Path};

pub(super) fn setup(root: &Path, repo: &Path) {
    let bin = root.join("builtin-bin");
    fs::create_dir_all(repo.join("tools")).unwrap();
    fs::create_dir(repo.join("web")).unwrap();
    fs::write(repo.join("web/playwright.config.ts"), "").unwrap();
    fs::write(repo.join("web/package.json"), "{}").unwrap();
    fs::create_dir(&bin).unwrap();
    for file in [
        "builtin-bin/git",
        "builtin-bin/arrival",
        "builtin-bin/claude",
        "builtin-bin/gh",
        "builtin-bin/cargo",
        "builtin-bin/node",
        "fake-systemd-run",
        "unit-status",
    ] {
        fixture_link(&root.join(file));
    }
    let git = |args: &[&str]| run(repo, args);
    git(&["init", "-qb", "main"]);
    git(&["config", "user.name", "Fixture"]);
    git(&["config", "user.email", concat!("fixture@", "example.test")]);
    git(&["init", "--bare", "-q", ".git/origin"]);
    git(&["remote", "add", "origin", ".git/origin"]);
    installer(repo);
    fs::write(repo.join("tools/public-exceptions.txt"), "").unwrap();
    git(&["add", "."]);
    git(&["commit", "-qm", "base"]);
    git(&["push", "origin", "main"]);
    fs::write(
        root.join(".claude.json"),
        r#"{"oauthAccount":{"accountUuid":"account-private"}}"#,
    )
    .unwrap();
}

pub(super) fn overlord(w: &Workspace) -> super::super::Overlord {
    let stand = super::super::Overlord::start(w, vec![]);
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
    stand.quotas(json!({"accounts":[{"id":"claude:1a40d318853e04e906f7","provider":"claude","updated_at":now,"windows":[{"remaining":75}]}]}));
    stand
}

pub(super) fn start_with_pi(w: &mut Workspace) {
    let path = w.store.join("worker-local.json");
    let _ = fs::remove_file(&path);
    let pending = w.directory.path().join("arrival-awaits-pi-reading");
    fs::write(&pending, "").unwrap();
    w.start();
    let root = w.directory.path();
    wait(root, "initial survey", || path.exists());
    let at = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
    let survey = json!({"host":"host-a","checked_at":at,"agents":{"pi":{
        "profile":"recognized","observer":true,"configured":true,"quota":null,
        "credits":{"observed_at":at,"error":null,"snapshot":{
            "currency":"USD","balance_micros":1000000,"credit_limit_micros":0,
            "available_balance_micros":1000000,"model_credits":[],
            "key_status":"active","suspension_reason":null,"spending_limit":null
        }}
    }}});
    fs::write(path, json!([survey, []]).to_string()).unwrap();
    fs::remove_file(pending).unwrap();
}

impl Workspace {
    pub(crate) fn arrival_fixture(&self, server: &mut std::process::Command) {
        for (name, _) in std::env::vars_os() {
            if name.as_encoded_bytes().starts_with(b"AC_LANDING_ARRIVAL_") {
                server.env_remove(name);
            }
        }
        let root = self.directory.path();
        let adapter = root.join("builtin-bin/arrival");
        let mode = fs::read_to_string(root.join("arrival-fixture")).unwrap_or_default();
        match mode.as_str() {
            "none" => return,
            "empty" => server.env("AC_LANDING_ARRIVAL_CLAUDE", ""),
            "relative" => server.env("AC_LANDING_ARRIVAL_CLAUDE", "invalid"),
            "typo" => server.env("AC_LANDING_ARRIVAL_CLAUDE_BAD", &adapter),
            "author" => server.env("AC_LANDING_ARRIVAL_CODEX", &adapter),
            "" => server
                .env("AC_LANDING_ARRIVAL_CLAUDE", &adapter)
                .env("AC_LANDING_ARRIVAL_PI", &adapter),
            _ => panic!("unexpected arrival fixture"),
        };
    }
}

fn pending(file: &str) -> Workspace {
    let mut w = workspace();
    let root = w.directory.path().canonicalize().unwrap();
    let repo = root.join("builtin-checkout");
    setup(&root, &repo);
    let git = |args: &[&str]| run(&repo, args);
    git(&["switch", "-qc", "worker"]);
    fs::write(repo.join(file), "retry").unwrap();
    git(&["add", "."]);
    git(&["commit", "-qm", "worker"]);
    let commit = git(&["rev-parse", "HEAD"]);
    git(&["switch", "-q", "main"]);
    fs::write(repo.join("caller"), "new caller").unwrap();
    git(&["add", "."]);
    git(&["commit", "-qm", "caller"]);
    git(&["push", "origin", "main"]);
    git(&["update-ref", "-d", "refs/remotes/origin/main"]);
    let task = "ws-request-task";
    w.apply(
        "take",
        "worker-a",
        json!({"operation":"take","task":task,"expected":w.basis_for(task)}),
    );
    w.apply("arrival-report","worker-a",json!({"operation":"report","task":task,"expected":w.basis_for(task),
        "sortie":"ws-take","summary":"Land the change","commit":commit,"gate":{"status":"pass","observation":"passed"},
        "evidence":[{"reference":"ac:queue","observation":"routine"}]}));
    fs::write(
        root.join("repositories.json"),
        json!({"ac":repo}).to_string(),
    )
    .unwrap();
    fs::write(root.join("builtin-landing"), "").unwrap();
    w.stop();
    let _ = overlord(&w);
    w
}

fn held(w: &mut Workspace, mode: &str, reason: &str) {
    let root = w.directory.path().to_owned();
    fs::write(root.join("arrival-fixture"), mode).unwrap();
    w.start();
    wait(&root, "arrival hold", || {
        fs::read_to_string(root.join("server.stderr"))
            .unwrap_or_default()
            .contains(reason)
    });
    w.stop();
    assert!(w.store.join("arrival-required").exists());
    assert!(!root.join("created").exists());
    assert!(
        run(
            &root.join("builtin-checkout"),
            &["ls-remote", "--heads", "origin", "ac-report-*"]
        )
        .is_empty()
    );
}

#[test]
fn unconfigured_and_approved_reports_publish_for_the_existing_review() {
    for (mode, required) in [("none", false), ("", true)] {
        let mut w = pending("ordinary");
        let root = w.directory.path().to_owned();
        fs::write(root.join("arrival-fixture"), mode).unwrap();
        w.start();
        wait(&root, "ordinary publication", || {
            root.join("created").exists()
        });
        assert_eq!(w.store.join("arrival-required").exists(), required);
        assert!(!root.join("sent").exists());
        assert_eq!(
            run(
                &root.join("builtin-checkout"),
                &["ls-remote", "--heads", "origin", "ac-report-*"]
            )
            .lines()
            .count(),
            1
        );
    }
}

#[test]
fn unusable_or_same_author_routes_are_still_an_opt_in() {
    for mode in ["empty", "relative", "typo", "author"] {
        let mut w = pending("ordinary");
        let reason = "Configure an independent AC_LANDING_ARRIVAL provider";
        held(&mut w, mode, reason);
        held(&mut w, "none", reason);
    }
}

#[test]
fn invalid_or_deferred_reviews_survive_lost_service_settings() {
    for file in ["defer-arrival", "invalid-arrival", "self-arrival"] {
        let mut w = pending(file);
        held(&mut w, "", "Arrival deferred.");
        held(&mut w, "none", "Arrival deferred.");
    }
}

#[test]
fn blocker_on_combined_tree_returns_before_any_publication() {
    let mut w = pending("reject-arrival");
    let root = w.directory.path().to_owned();
    let repo = root.join("builtin-checkout");
    let git = |args: &[&str]| run(&repo, args);
    let task = "ws-request-task";
    start_with_pi(&mut w);
    wait(&root, "arrival blocker returned", || {
        w.show()["comments"].as_array().unwrap().iter().any(|c| {
            c["thread"] == task
                && c["body"]
                    .as_str()
                    .is_some_and(|s| s.contains("retry loses the marker") && s.contains("1 of 2"))
        })
    });
    assert!(git(&["ls-remote", "--heads", "origin", "ac-report-*"]).is_empty());
    assert!(!root.join("created").exists());
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let attempts: i64 = db
        .query_row(
            "SELECT attempts FROM landing_progress WHERE task=?1 AND status='retry'",
            [task],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(attempts, 0);
    w.stop();
    w.start();
    assert_eq!(
        db.query_row(
            "SELECT rounds FROM landing_review_rounds WHERE task=?1",
            [task],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        1
    );
    assert_eq!(
        w.show()["comments"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["id"].as_str().is_some_and(|id| id.starts_with("repair-")))
            .count(),
        1
    );
}

fn changed_caller_before_effect(phase: &str, already_published: usize) {
    let mut w = pending("ordinary");
    let root = w.directory.path().to_owned();
    let repo = root.join("builtin-checkout");
    let git = |args: &[&str]| run(&repo, args);
    git(&["switch", "-qc", "next"]);
    fs::write(repo.join("reject-arrival"), "incompatible caller").unwrap();
    git(&["add", "."]);
    git(&["commit", "-qm", "change caller"]);
    git(&["push", "origin", "next"]);
    git(&["switch", "-q", "main"]);
    fs::write(root.join("advance-on"), phase).unwrap();
    start_with_pi(&mut w);
    let retried = || {
        w.show()["comments"].as_array().unwrap().iter().any(|c| {
            c["thread"] == "ws-request-task"
                && c["body"]
                    .as_str()
                    .is_some_and(|s| s.contains("retry loses the marker"))
        })
    };
    wait(&root, "new caller reviewed", || {
        root.join("created").exists() || retried()
    });
    assert!(root.join("advanced").exists());
    assert!(!root.join("created").exists());
    assert!(!root.join("sent").exists());
    assert!(retried());
    let heads = git(&["ls-remote", "--heads", "origin", "ac-report-*"]);
    assert_eq!(heads.lines().count(), already_published);
}

#[test]
fn changed_caller_during_lookup_before_push_stops_the_branch() {
    changed_caller_before_effect("push", 0);
}

#[test]
fn changed_caller_during_lookup_before_creation_stops_the_pr() {
    changed_caller_before_effect("create", 1);
}

#[test]
fn block_recheck_allows_writes_and_discards_replaced_reports_or_owners() {
    for handoff in [false, true] {
        let mut w = pending("reject-arrival");
        let root = w.directory.path().to_owned();
        fs::write(root.join("pause-block-fetch"), "").unwrap();
        start_with_pi(&mut w);
        wait(&root, "blocker fetch", || {
            root.join("fetch-paused").exists()
        });
        let lane = fs::File::open(w.store.join("landing.lock")).unwrap();
        assert!(lane.try_lock().is_err());
        let task = "ws-request-task";
        let (actor, change) = if handoff {
            (
                "worker-a",
                json!({"operation":"bind","commission":"builtin-commission","generation":1,"session":"worker-a","reason":"Rotate main","evidence":[{"reference":"fixture","observation":"Registered"}]}),
            )
        } else {
            (
                "commander",
                json!({"operation":"assess","task":task,"expected":w.basis_for(task),"report":"ws-arrival-report","verdict":"reject","summary":"Return to author","evidence":[{"reference":"fixture","observation":"Needs repair."}]}),
            )
        };
        let output = w.command("during-fetch", actor, change).output().unwrap();
        if output.status.success() && !handoff {
            w.apply(
                "take2",
                "worker-a",
                json!({"operation":"take","task":task,"expected":w.basis_for(task)}),
            );
            let commit = run(&root.join("builtin-checkout"), &["rev-parse", "worker"]);
            w.apply("replaced","worker-a",json!({"operation":"report","task":task,"expected":w.basis_for(task),
                "sortie":"ws-take2","summary":"Replacement","commit":commit,"gate":{"status":"pass","observation":"passed"},
                "evidence":[{"reference":"ac:queue","observation":"routine"}]}));
        }
        fs::write(root.join("resume-fetch"), "").unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        wait(&root, "blocker rechecked", || lane.try_lock().is_ok());
        let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
        let retried: bool = db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM landing_progress WHERE status='retry')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(!retried);
        assert!(!w.show()["comments"].as_array().unwrap().iter().any(|c| {
            c["id"]
                .as_str()
                .is_some_and(|id| id.starts_with("repair-") || id.starts_with("landing-review-"))
        }));
        assert!(!root.join("created").exists());
    }
}

#[test]
fn base_move_during_block_fetch_leaves_no_stale_repair() {
    let mut w = pending("reject-arrival");
    let root = w.directory.path().to_owned();
    let repo = root.join("builtin-checkout");
    fs::write(root.join("pause-block-fetch"), "").unwrap();
    start_with_pi(&mut w);
    wait(&root, "blocker fetch", || {
        root.join("fetch-paused").exists()
    });
    let lane = fs::File::open(w.store.join("landing.lock")).unwrap();
    assert!(lane.try_lock().is_err());
    let base = run(&repo, &["rev-parse", "main"]);
    let tree = run(&repo, &["rev-parse", "main^{tree}"]);
    let moved = run(
        &repo,
        &["commit-tree", &tree, "-p", &base, "-m", "main moved"],
    );
    run(
        &repo,
        &["push", "origin", &format!("{moved}:refs/heads/main")],
    );
    fs::write(root.join("resume-fetch"), "").unwrap();
    wait(&root, "blocker rechecked", || lane.try_lock().is_ok());
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let retried: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM landing_progress WHERE status='retry')",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(!retried);
    assert!(!w.show()["comments"].as_array().unwrap().iter().any(|c| {
        c["id"]
            .as_str()
            .is_some_and(|id| id.starts_with("repair-") || id.starts_with("landing-review-"))
    }));
    assert!(!root.join("created").exists());
}
