use super::{Workspace, run, workspace};
use crate::upgrade_test::{fixture_link, installer};
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};

fn wait(root: &Path, phase: &str, check: impl Fn() -> bool) {
    let until = Instant::now() + Duration::from_secs(40);
    while !check() {
        assert!(
            Instant::now() < until,
            "{phase} {:?}",
            fs::read_to_string(root.join("server.stderr"))
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn twice(root: &Path, marker: &str) {
    wait(root, marker, || {
        fs::read_to_string(root.join(marker))
            .unwrap_or_default()
            .lines()
            .count()
            >= 2
    });
}

fn web_trial(root: &Path, repo: &Path, merged: &str) {
    let log = || fs::read_to_string(root.join("server.stderr")).unwrap();
    let captures = repo.join(".git/ac-screens");
    let unsent = || {
        assert!(!repo.join(".git/ac-landing-pending").exists());
        assert!(!root.join("sent").exists());
    };
    wait(root, "wrong trial", || log().contains("differ from Verify"));
    unsent();
    assert!(!captures.exists() && !root.join("failed-builds").exists());
    run(
        repo,
        &["push", "origin", &format!("+{merged}:refs/pull/7/merge")],
    );
    twice(root, "failed-builds");
    unsent();
    let photos = root.join("photos");
    fs::create_dir(&photos).unwrap();
    for (size, w, h) in [("390x844-touch", 390, 844), ("1280x800", 1280, 800)] {
        let mut data = vec![];
        let mut encoder = png::Encoder::new(&mut data, w, h);
        encoder.set_color(png::ColorType::Rgb);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&vec![0; (3 * w * h) as usize])
            .unwrap();
        for page in [
            "level0",
            "repository",
            "goal-board",
            "postit",
            "files",
            "links",
        ] {
            fs::write(photos.join(format!("{page}-{size}.png")), &data).unwrap();
        }
    }
    fs::copy(root.join("ci"), root.join("green")).unwrap();
    fs::write(root.join("paused"), r#"{"workflow_runs":[]}"#).unwrap();
    fs::write(root.join("pause-driver"), "").unwrap();
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_ac"), root.join("screen-ac")).unwrap();
    twice(root, "failed-drivers");
    unsent();
    fs::remove_file(root.join("pause-driver")).unwrap();
    wait(root, "Verify changed during capture", || {
        log().contains("No Verify pull_request run")
    });
    unsent();
    assert_eq!(
        log().matches("Screen build failed at cargo build").count(),
        1
    );
    assert_eq!(
        log().matches("fixture browser unavailable").count(),
        0,
        "{}",
        log()
    );
    assert_eq!(log().matches("Screen browser failed").count(), 1);
    assert_eq!(fs::read_dir(&captures).unwrap().count(), 1);
    let slots: Value =
        serde_json::from_slice(&fs::read(root.join("builtin-slots/state.json")).unwrap()).unwrap();
    assert!(
        slots["slots"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| s["holder"].is_null())
    );
    fs::rename(root.join("green"), root.join("ci")).unwrap();
}

fn pause(w: &Workspace, task: &str, key: &str, main: &str) {
    let basis = w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == task)
        .unwrap()["basis"]
        .clone();
    w.apply(key, main, json!({"operation":"question","thread":task,"basis":basis,"body":"Install now?","options":[],"respondent":"commander","affects":[],"supersedes":null}));
}

fn handoff_while_waiting(w: &mut Workspace, root: &Path, task: &str, head: &str) {
    let log = root.join("server.stderr");
    let held = || {
        fs::read_to_string(&log)
            .unwrap_or_default()
            .lines()
            .any(|line| line.contains(head) && line.contains("decision clear=false"))
    };
    wait(root, "unanswered question", held);
    w.apply("handoff", "worker-a", json!({"operation":"bind","commission":"builtin-commission","generation":1,"session":"worker-a","reason":"Rotate main","evidence":[{"reference":"fixture","observation":"Registered"}]}));
    w.stop();
    fs::remove_file(&log).unwrap();
    fs::write(root.join("queue-handoff"), "").unwrap();
    w.start();
    wait(root, "successor waiting on same question", held);
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let fenced: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM landing_install_fence WHERE task=?1)",
            [task],
            |row| row.get(0),
        )
        .unwrap();
    assert!(!fenced, "{}", fs::read_to_string(&log).unwrap());
    let view = w.show();
    let comments: Vec<_> = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["thread"] == task && c["id"].as_str().unwrap().starts_with("landing-review-"))
        .collect();
    assert_eq!(comments.len(), 1);
    assert_eq!(comments[0]["actor"], "worker-b");
    assert!(!root.join("sent").exists());
    // A bad parked record must hold only its own report.
    assert_eq!(db.execute("UPDATE landing_checks SET snapshot=json_remove(snapshot,'$.head') WHERE report='ws-decision-a-report'", []).unwrap(),1);
    w.apply("clear-merge", "commander", json!({"operation":"withdraw_question","thread":task,"question":"pause-merge","reason":"Settled"}));
}

#[test]
fn automatic_queue_reviews_only_the_integration_and_waits_through_install() {
    let mut w = workspace();
    let root = w.directory.path().canonicalize().unwrap();
    let repo = root.join("builtin-checkout");
    let bin = root.join("builtin-bin");
    fs::create_dir_all(repo.join("tools")).unwrap();
    fs::create_dir(repo.join("web")).unwrap();
    fs::write(repo.join("web/look.mjs"), "").unwrap();
    fs::write(repo.join("web/package.json"), "{}").unwrap();
    fs::create_dir(&bin).unwrap();
    for file in [
        "builtin-bin/git",
        "builtin-bin/gh",
        "builtin-bin/cargo",
        "builtin-bin/npm",
        "builtin-bin/node",
        "fake-systemd-run",
        "unit-status",
    ] {
        fixture_link(&root.join(file));
    }
    let git = |args: &[&str]| run(&repo, args);
    git(&["init", "-qb", "main"]);
    git(&["config", "user.name", "Fixture"]);
    git(&["config", "user.email", concat!("fixture@", "example.test")]);
    git(&["init", "--bare", "-q", ".git/origin"]);
    git(&["remote", "add", "origin", ".git/origin"]);
    installer(&repo);
    fs::write(repo.join("tools/public-exceptions.txt"), "").unwrap();
    git(&["add", "."]);
    git(&["commit", "-qm", "base"]);
    git(&["push", "origin", "main"]);
    let mut base = git(&["rev-parse", "main"]);
    let mut reports = Vec::new();
    w.apply(
        "six-goals",
        "commander",
        json!({"operation":"wip","limit":6,"reason":"Exercise six independent reports"}),
    );
    for name in [
        "manual",
        "decision-a",
        "decision-b",
        "first",
        "second",
        "third",
    ] {
        git(&["switch", "-qc", name, "main"]);
        let file = if name == "second" { "web/second" } else { name };
        fs::write(repo.join(file), name).unwrap();
        git(&["add", file]);
        git(&["commit", "-qm", name]);
        let commit = git(&["rev-parse", "HEAD"]);
        let task = if name == "manual" {
            "ws-request-task".to_owned()
        } else {
            w.apply(name,"commander",json!({"operation":"open","title":name,"body":"Queue fixture","requirements":"Land the change","session":"worker-a","consumer":"commander"}));
            reports.push(commit.clone());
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
            "gate":{"status":"pass","observation":"Verified locally"},
            "evidence":[{"reference":marker,"observation":mode}]}),
        );
    }
    git(&["switch", "-q", "main"]);
    let save = |file: &str, data: Value| {
        let tmp = root.join("staging");
        fs::write(&tmp, data.to_string()).unwrap();
        fs::rename(tmp, root.join(file)).unwrap();
    };
    save("repositories.json", json!({"ac":repo}));
    for file in ["serial-queue", "builtin-landing"] {
        fs::write(root.join(file), "").unwrap();
    }
    w.stop();
    w.start();
    let revision = w.store.join("runtime/current/revision");
    let hold = repo.join(".git/ac-landing-pending");
    let branches = || git(&["ls-remote", "--heads", "origin", "ac-report-*"]);
    let mut expected = 5;
    for (turn, report) in reports.iter().take(4).enumerate() {
        let index = turn.saturating_sub(2);
        wait(&root, "all independent PRs", || {
            branches().lines().count() == expected
        });
        wait(&root, "PR creation", || root.join("created").exists());
        let find = || {
            let bytes = fs::read(root.join("created")).ok()?;
            serde_json::Deserializer::from_slice(&bytes)
                .into_iter::<Value>()
                .flatten()
                .find_map(|pr| {
                    let branch = pr["head"].as_str()?.to_owned();
                    let head = git(&["rev-parse", &format!("origin/{branch}")]);
                    (git(&["show", "-s", "--format=%P", &head]) == format!("{base} {report}"))
                        .then_some((branch, head))
                })
        };
        wait(&root, "matching integration", || find().is_some());
        let (branch, head) = find().unwrap();
        let branch = branch.as_str();
        assert_eq!(
            git(&["show", "-s", "--format=%P", &head]),
            format!("{base} {report}")
        );
        assert_eq!(branches().lines().count(), expected);
        let tree = git(&["rev-parse", &format!("{head}^{{tree}}")]);
        let merged = git(&[
            "commit-tree",
            &tree,
            "-p",
            &base,
            "-p",
            &head,
            "-m",
            "merge",
        ]);
        let owner = json!({"full_name":"spilist/agent-company"});
        let pr = json!({"number":7,"node_id":"pr","state":"open","mergeable":true,"draft":false,
            "head":{"ref":branch,"sha":head,"repo":owner},"base":{"ref":"main","sha":base,"repo":owner},
            "changed_files":1,"user":{"login":"worker"}});
        save("pr", pr.clone());
        let filename = if index == 0 { "first" } else { "web/second" };
        save("files", json!([{"filename":filename,"status":"added"}]));
        let mut comments = json!([{"id":12,"user":{"login":"spilist"},
            "body":format!("Independent review · Ready\nReviewed head: {head}\nBase: {base}\n\nNo blockers.")}]);
        save("comments", comments.clone());
        save(
            "ci",
            json!({"workflow_runs":[{"id":9,"event":"pull_request","name":"Verify","head_sha":head,
            "status":"completed","conclusion":"success","pull_requests":[pr]}]}),
        );
        save(
            "jobs",
            json!({"total_count":2,"jobs":[{"name":"verify","head_sha":head,"conclusion":"success",
            "steps":[{"name":format!("Record tree for PR #7 base {base} merge {merged}"),"conclusion":"success"},{"name":format!("Verified tree {tree}"),"conclusion":"success"}]},
            {"name":"docs","head_sha":head,"conclusion":"success"}]}),
        );
        let green = |sha: &str| {
            save(
                "original-jobs",
                json!({"total_count":1,"jobs":[{"name":"verify","run_id":8,"run_attempt":1,"head_sha":sha,"conclusion":"success"}]}),
            );
            let original = json!({"id":8,"run_attempt":1,"event":"push","name":"Verify","head_sha":sha,
                "head_branch":"main","status":"completed","conclusion":"success"});
            save("main", json!({"workflow_runs":[original]}));
            save("original", original);
        };
        green(&base);
        let mut closed = pr.clone();
        closed["merged"] = json!(true);
        closed["merge_commit_sha"] = json!(merged);
        save("merged", closed);
        save(
            "commit",
            json!({"sha":merged,"tree":{"sha":tree},"parents":[{"sha":base},{"sha":head}]}),
        );
        if index == 1 {
            git(&["push", "origin", &format!("{head}:refs/pull/7/merge")]);
        }
        let name = ["decision-a", "decision-b", "first", "second"][turn];
        let judge = |w: &Workspace| {
            super::decide(
                w,
                &format!("ws-{name}-task"),
                &format!("ws-{name}-report"),
                if index == 0 { "worker-b" } else { "worker-a" },
                "pass",
            )
        };
        if turn < 2 {
            save(branch, pr);
            judge(&w);
            let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
            wait(&root, "decision parked", || {
                db.query_row(
                    "SELECT count(*) FROM landing_checks WHERE json_extract(snapshot,'$.ready')=0",
                    [],
                    |row| row.get::<_, i64>(0),
                )
                .unwrap()
                    == turn as i64 + 1
            });
            assert!(!hold.exists() && !root.join("sent").exists());
            continue;
        }
        let task = "ws-first-task";
        if index == 0 {
            pause(&w, task, "pause-merge", "worker-b");
        }
        save(branch, pr);
        if index == 0 {
            judge(&w);
            handoff_while_waiting(&mut w, &root, task, &head);
        } else {
            web_trial(&root, &repo, &merged);
            judge(&w);
        }
        wait(&root, "merge", || root.join("sent").exists());
        if index == 0 {
            assert!(
                fs::read_to_string(root.join("server.stderr"))
                    .unwrap()
                    .contains("Missing decision head")
            );
        }
        git(&["push", "origin", &format!("{merged}:refs/heads/main")]);
        if index == 0 {
            comments
                .as_array_mut()
                .unwrap()
                .push(json!({"id":13,"user":{"login":"worker"},"body":"Follow-up evidence"}));
            save("comments", comments.clone());
        } else {
            let saved: Value = serde_json::from_slice(&fs::read(&hold).unwrap()).unwrap();
            let screens = &saved["screens"];
            assert_eq!(screens["merge"], merged);
            assert_eq!(screens["outcome"], "no visible change");
            assert_eq!(screens["photos"].as_array().unwrap().len(), 12);
        }
        wait(&root, "old push held", || {
            fs::read_to_string(root.join("server.stderr"))
                .unwrap_or_default()
                .contains(&format!("No matching Verify push run for {merged}"))
        });
        assert!(hold.exists());
        assert_ne!(fs::read_to_string(&revision).ok(), Some(merged.clone()));
        assert_eq!(branches().lines().count(), expected);
        let sent: Value = serde_json::from_slice(&fs::read(root.join("sent")).unwrap()).unwrap();
        assert_eq!(sent["sha"], head);
        green(&merged);
        if index == 0 {
            let log = || fs::read_to_string(root.join("server.stderr")).unwrap();
            let reason = "Installation decision no longer clear";
            let original = fs::read(&hold).unwrap();
            let prior = &serde_json::from_slice::<Value>(&original).unwrap()["review"];
            let evidence: Value = super::until("updated discussion notice", || {
                w.show()["comments"].as_array()?.iter().find_map(|c| {
                    if c["thread"] != task || !c["id"].as_str()?.starts_with("review-needed-") {
                        return None;
                    }
                    let current: Value = serde_json::from_str(
                        c["body"].as_str()?.split_once("docs/Landing.md for ")?.1,
                    )
                    .ok()?;
                    (&current != prior).then_some(current)
                })
            });
            assert!(!w.store.join("landing-install.json").exists());
            assert_eq!(fs::read(&hold).unwrap(), original);
            let decide = |key: &str, verdict: &str| {
                w.apply(
                    key,
                    "worker-a",
                    json!({"operation":"comment","landing_review":true,"thread":task,"report":"ws-first-report",
                    "body":json!({"review":evidence,"verdict":verdict}).to_string()}),
                );
            };
            pause(&w, task, "pause-install", "worker-a");
            decide("pass-reply", "pass");
            wait(&root, "late question", || log().contains(reason));
            fs::write(root.join("count-polls"), "").unwrap();
            twice(&root, "polls");
            assert!(!w.store.join("landing-install.json").exists() && hold.exists());
            decide("late-block", "blocker");
            w.apply("clear-install", "commander", json!({"operation":"withdraw_question","thread":task,"question":"pause-install","reason":"Settled"}));
            wait(&root, "late main blocker", || {
                log().contains("Installation review held")
            });
            assert!(!w.store.join("landing-install.json").exists() && hold.exists());
            decide("resolve-block", "pass");
            assert_eq!(log().matches(reason).count(), 1);
            wait(&root, "installation reserved", || {
                w.store.join("landing-install.json").exists()
                    && fs::read_to_string(&revision).ok() == Some(merged.clone())
            });
            w.stop();
            let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
            // An unrelated superseded report must not prevent the owner from completing.
            db.execute("INSERT INTO landing_progress(task,report,status) VALUES('superseded','old','active')", []).unwrap();
            assert!(hold.exists() && w.store.join("landing-install.json").exists());
            comments
                .as_array_mut()
                .unwrap()
                .push(json!({"id":14,"user":{"login":"worker"},"body":"After launch"}));
            save("comments", comments);
            w.start();
            wait(&root, "installed receipt", || !hold.exists());
            let saved: String = db
                .query_row(
                    "SELECT review_receipt FROM landing_progress WHERE task=?1 AND status='done'",
                    [task],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(saved, evidence.to_string());
        }
        wait(&root, "installation", || {
            !hold.exists() && fs::read_to_string(&revision).ok() == Some(merged.clone())
        });
        assert_eq!(git(&["rev-parse", "main"]), merged);
        let requests = fs::read(root.join("sent")).unwrap();
        assert_eq!(serde_json::from_slice::<Value>(&requests).unwrap(), sent);
        let launches = fs::read_to_string(root.join("launches")).unwrap();
        assert_eq!(launches.lines().collect::<Vec<_>>(), [merged.as_str()]);
        for file in ["created", "sent", "launches"] {
            fs::remove_file(root.join(file)).unwrap();
        }
        expected += 2;
        base = merged;
    }
    assert!(repo.join("first").exists() && repo.join("web/second").exists());
    assert!(!repo.join("manual").exists());
    let view = w.show();
    assert!(
        !view["comments"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["id"].as_str().unwrap().starts_with("repair-"))
    );
}
