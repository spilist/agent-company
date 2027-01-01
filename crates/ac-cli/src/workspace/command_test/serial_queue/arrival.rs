use super::{Workspace, git, wait, workspace};
use crate::upgrade_test::{fixture_link, installer};
use ac_agents::file_lock::FileLock;
use serde_json::{Value, json};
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
    let git = |args: &[&str]| git(repo, args);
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
    crate::delivery::worker_helpers::opencode_login(root);
    fs::write(
        root.join(".claude.json"),
        r#"{"oauthAccount":{"accountUuid":"account-private"}}"#,
    )
    .unwrap();
}

pub(super) fn overlord(w: &Workspace) -> crate::overlord::Overlord {
    let stand = crate::overlord::Overlord::start(w, vec![]);
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
    stand.quotas(json!({"accounts":[{"id":"claude:1a40d318853e04e906f7","provider":"claude","updated_at":now,"windows":[{"remaining":75}]},
        {"id":"go:1a40d318853e04e906f7","provider":"go","updated_at":now,"windows":[{"label":"5h","remaining":70},{"label":"7d","remaining":30},{"label":"month","remaining":50}]}]}));
    stand
}

pub(crate) fn deliver(
    w: &mut Workspace,
    repo: &std::path::Path,
    name: &str,
    from: &str,
    files: &[&str],
) -> String {
    let macos_scope = include_str!("../../../../../../tools/verification_scope.txt").trim();
    let tree = repo.with_file_name(format!("deliver-{name}"));
    let path = tree.to_str().unwrap();
    git(repo, &["worktree", "add", "-qb", name, path, from]);
    for &file in files {
        fs::write(tree.join(file), name).unwrap();
        git(&tree, &["add", file]);
    }
    git(&tree, &["commit", "-qm", name]);
    let commit = git(&tree, &["rev-parse", "HEAD"]);
    git(repo, &["worktree", "remove", path]);
    let task = if name == "manual" {
        "ws-request-task".to_owned()
    } else {
        let repository = (name == "foreign").then_some(name);
        if repository.is_some() {
            w.apply("foreign-repo","commander",json!({"operation":"repository","slug":name,"remote":"https://github.com/other/repo.git","reason":"Fixture"}));
        }
        w.apply(name,"commander",json!({"operation":"open","title":name,"body":"Queue fixture","requirements":"Land the change","session":"worker-a","consumer":"commander","repository":repository}));
        format!("ws-{name}-task")
    };
    w.apply(
        &format!("{name}-take"),
        "worker-a",
        json!({"operation":"take","task":task,"expected":w.basis_for(&task)}),
    );
    let marker = if name == "manual" {
        "fixture"
    } else {
        "ac:queue"
    };
    let mode = if name.starts_with("decision") {
        "decision"
    } else {
        "routine"
    };
    w.apply(
        &format!("{name}-report"),
        "worker-a",
        json!({"operation":"report","task":task,"expected":w.basis_for(&task),
        "sortie":format!("ws-{name}-take"),"summary":"Done","commit":commit,
        "gate":{"status":"pass","observation":if name=="first" {macos_scope} else {"Verified locally"}},
        "evidence":[{"reference":marker,"observation":mode}]}),
    );
    commit
}

pub(crate) fn setup_with(names: &[&str], lanes: bool, arrival: &str) -> (Workspace, Vec<String>) {
    let mut w = workspace();
    let root = w.directory.path().canonicalize().unwrap();
    let repo = root.join("builtin-checkout");
    setup(&root, &repo);
    let _ = overlord(&w);
    let git = |args: &[&str]| git(&repo, args);
    let mut reports = Vec::new();
    w.apply(
        "six-goals",
        "commander",
        json!({"operation":"wip","limit":6,"reason":"Exercise six independent reports"}),
    );
    fs::write(repo.join("clash"), "main").unwrap();
    git(&["add", "clash"]);
    git(&["commit", "-qm", "clash"]);
    git(&["push", "-q", "origin", "main"]);
    for &name in names {
        let (name, file) = name.split_once('+').unwrap_or((name, name));
        let commit = deliver(&mut w, &repo, name, "main", &[file]);
        if name != "manual" {
            reports.push(commit);
        }
    }
    let save = |file: &str, data: Value| {
        let tmp = root.join("staging");
        fs::write(&tmp, data.to_string()).unwrap();
        fs::rename(tmp, root.join(file)).unwrap();
    };
    save("repositories.json", json!({"ac":repo}));
    fs::write(root.join("arrival-fixture"), arrival).unwrap();
    fs::write(
        root.join("state-home"),
        root.join("state").to_str().unwrap(),
    )
    .unwrap();
    fs::write(root.join("builtin-landing"), "").unwrap();
    if lanes {
        fs::create_dir(root.join("lanes")).unwrap();
    }
    w.stop();
    w.start();
    (w, reports)
}

fn pending(file: &str) -> Workspace {
    let mut w = workspace();
    let root = w.directory.path().canonicalize().unwrap();
    let repo = root.join("builtin-checkout");
    setup(&root, &repo);
    let git = |args: &[&str]| git(&repo, args);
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
        git(
            &root.join("builtin-checkout"),
            &["ls-remote", "--heads", "origin", "ac-report-*"]
        )
        .is_empty()
    );
}

#[test]
fn unusable_or_same_author_routes_are_still_an_opt_in() {
    let mut w = pending("ordinary");
    let reason = "Configure an independent AC_LANDING_ARRIVAL provider";
    for mode in ["empty", "relative", "typo", "author"] {
        let _ = fs::remove_file(w.store.join("arrival-required"));
        held(&mut w, mode, reason);
    }
    held(&mut w, "none", reason);
}

#[test]
fn a_hold_for_unusable_reviews_survives_lost_service_settings() {
    let mut w = pending("unusable-arrival");
    held(&mut w, "", "Arrival deferred.");
    held(&mut w, "none", "Arrival deferred.");

    let mut w = pending("deferred-arrival");
    for mode in ["", "", "none"] {
        held(&mut w, mode, "claude check reviewer sign-in");
        let root = w.directory.path();
        let log = fs::read_to_string(root.join("server.stderr")).unwrap();
        let line = log
            .lines()
            .find(|s| s.contains("claude check reviewer sign-in"))
            .unwrap();
        assert!(line.contains("opencode wait for capacity") && line.contains("Inspect arrival-"));
        assert!(!line.contains("private-review-sentinel") && !line.contains("builtin-bin"));
        let calls = fs::read_to_string(root.join("builtin-bin/calls")).unwrap();
        let mut providers: Vec<_> = calls.lines().collect();
        providers.sort_unstable();
        assert_eq!(providers, ["claude", "opencode"]);
    }
}

#[test]
fn blocker_on_combined_tree_returns_before_any_publication() {
    let mut w = pending("reject-arrival");
    let root = w.directory.path().to_owned();
    let repo = root.join("builtin-checkout");
    let git = |args: &[&str]| git(&repo, args);
    let task = "ws-request-task";
    w.start();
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

#[test]
fn a_caller_changed_during_lookup_stops_the_branch_or_the_pull_request() {
    for (phase, already_published) in [("push", 0), ("create", 1)] {
        let mut w = pending("ordinary");
        let root = w.directory.path().to_owned();
        let repo = root.join("builtin-checkout");
        let git = |args: &[&str]| git(&repo, args);
        git(&["switch", "-qc", "next"]);
        fs::write(repo.join("reject-arrival"), "incompatible caller").unwrap();
        git(&["add", "."]);
        git(&["commit", "-qm", "change caller"]);
        git(&["push", "origin", "next"]);
        git(&["switch", "-q", "main"]);
        fs::write(root.join("advance-on"), phase).unwrap();
        w.start();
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
        assert_eq!(heads.lines().count(), already_published, "{phase}");
    }
}

#[test]
fn block_recheck_allows_writes_and_discards_a_replaced_report_owner_or_base() {
    for change in ["base", "report", "owner"] {
        let mut w = pending("reject-arrival");
        let root = w.directory.path().to_owned();
        let repo = root.join("builtin-checkout");
        fs::write(root.join("pause-block-fetch"), "").unwrap();
        w.start();
        wait(&root, "blocker fetch", || {
            root.join("fetch-paused").exists()
        });
        let lane = fs::File::open(w.store.join("landing.lock")).unwrap();
        let attempt = || FileLock::attempt(lane.try_clone().unwrap()).ok();
        assert!(attempt().is_none());
        let task = "ws-request-task";
        let mut moved = None;
        match change {
            "report" => {
                w.apply("during-fetch","commander",json!({"operation":"assess","task":task,"expected":w.basis_for(task),"report":"ws-arrival-report","verdict":"reject","summary":"Return to author","evidence":[{"reference":"fixture","observation":"Needs repair."}]}));
                w.apply(
                    "take2",
                    "worker-a",
                    json!({"operation":"take","task":task,"expected":w.basis_for(task)}),
                );
                let commit = git(&repo, &["rev-parse", "worker"]);
                w.apply("replaced","worker-a",json!({"operation":"report","task":task,"expected":w.basis_for(task),
                    "sortie":"ws-take2","summary":"Replacement","commit":commit,"gate":{"status":"pass","observation":"passed"},
                    "evidence":[{"reference":"ac:queue","observation":"routine"}]}));
            }
            "owner" => {
                w.apply("during-fetch","worker-a",json!({"operation":"bind","commission":"builtin-commission","generation":1,"session":"worker-a","reason":"Rotate main","evidence":[{"reference":"fixture","observation":"Registered"}]}));
            }
            _ => {
                let next = git(
                    &repo,
                    &[
                        "commit-tree",
                        "main^{tree}",
                        "-p",
                        "main",
                        "-m",
                        "main moved",
                    ],
                );
                git(
                    &repo,
                    &["push", "origin", &format!("{next}:refs/heads/main")],
                );
                moved = Some(next);
            }
        }
        fs::write(root.join("resume-fetch"), "").unwrap();
        if let Some(moved) = moved {
            let repair = || {
                let view = w.show();
                let mut comments = view["comments"].as_array().unwrap().iter();
                comments
                    .find(|c| c["id"].as_str().is_some_and(|id| id.starts_with("repair-")))
                    .map(|c| c["body"].as_str().unwrap().to_owned())
            };
            wait(&root, "repair on the moved main", || repair().is_some());
            assert!(repair().unwrap().contains(&format!("on {moved} at")));
            continue;
        }
        let held = std::cell::OnceCell::new();
        wait(&root, "blocker rechecked", || {
            attempt().is_some_and(|lock| held.set(lock).is_ok())
        });
        let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
        let retried: bool = db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM landing_progress WHERE status='retry')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(!retried, "{change}");
        assert!(!w.show()["comments"].as_array().unwrap().iter().any(|c| {
            c["id"]
                .as_str()
                .is_some_and(|id| id.starts_with("repair-") || id.starts_with("landing-review-"))
        }));
        assert!(!root.join("created").exists());
    }
}
