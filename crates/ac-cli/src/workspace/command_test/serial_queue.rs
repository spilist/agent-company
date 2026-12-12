use super::{run, workspace};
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

#[test]
fn automatic_queue_reviews_only_the_integration_and_waits_through_install() {
    let mut w = workspace();
    let root = w.directory.path().canonicalize().unwrap();
    let repo = root.join("builtin-checkout");
    let bin = root.join("builtin-bin");
    fs::create_dir_all(repo.join("tools")).unwrap();
    fs::create_dir(&bin).unwrap();
    for file in [
        "builtin-bin/git",
        "builtin-bin/gh",
        "builtin-bin/cargo",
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
    for name in ["manual", "first", "second"] {
        git(&["switch", "-qc", name, "main"]);
        fs::write(repo.join(name), name).unwrap();
        git(&["add", name]);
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
        w.apply(
            &format!("{name}-report"),
            "worker-a",
            json!({"operation":"report","task":task,"expected":w.basis_for(&task),
            "sortie":format!("ws-{name}-take"),"summary":"Done","commit":commit,
            "gate":{"status":"pass","observation":"Verified locally"},
            "evidence":[{"reference":marker,"observation":"routine"}]}),
        );
    }
    git(&["switch", "-q", "main"]);
    let save = |file: &str, data: Value| fs::write(root.join(file), data.to_string()).unwrap();
    save("repositories.json", json!({"ac":repo}));
    for file in ["serial-queue", "builtin-landing"] {
        fs::write(root.join(file), "").unwrap();
    }
    w.stop();
    w.start();
    let revision = w.store.join("runtime/current/revision");
    let hold = repo.join(".git/ac-landing-pending");
    let branches = || git(&["ls-remote", "--heads", "origin", "ac-report-*"]);
    for (index, report) in reports.iter().enumerate() {
        wait(&root, "PR creation", || root.join("created").exists());
        let created: Value =
            serde_json::from_slice(&fs::read(root.join("created")).unwrap()).unwrap();
        let branch = created["head"].as_str().unwrap();
        let head = git(&["rev-parse", &format!("origin/{branch}")]);
        assert_eq!(
            git(&["show", "-s", "--format=%P", &head]),
            format!("{base} {report}")
        );
        assert_eq!(branches().lines().count(), index + 1);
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
        let mut pr = json!({"number":7,"node_id":"pr","state":"open","mergeable":true,"draft":false,
            "head":{"ref":branch,"sha":head,"repo":owner},"base":{"ref":"main","sha":base,"repo":owner},
            "changed_files":1,"user":{"login":"worker"}});
        save("pr", pr.clone());
        save("files", json!([{"filename":"input","status":"added"}]));
        save(
            "comments",
            json!([{"id":12,"user":{"login":"spilist"},
            "body":format!("Independent review · Ready\nReviewed head: {head}\nBase: {base}\n\nNo blockers.")}]),
        );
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
                "push",
                json!({"total_count":1,"jobs":[{"name":"verify","head_sha":sha,"conclusion":"success"}]}),
            );
            save(
                "main",
                json!({"workflow_runs":[{"id":8,"event":"push","name":"Verify","head_sha":sha,
                "head_branch":"main","status":"completed","conclusion":"success"}]}),
            );
        };
        green(&base);
        pr["merged"] = json!(true);
        pr["merge_commit_sha"] = json!(merged);
        save("merged", pr);
        save(
            "commit",
            json!({"sha":merged,"tree":{"sha":tree},"parents":[{"sha":base},{"sha":head}]}),
        );
        fs::copy(root.join("pr"), root.join(branch)).unwrap();
        wait(&root, "merge", || root.join("sent").exists());
        git(&["push", "origin", &format!("{merged}:refs/heads/main")]);
        w.stop();
        let comments = fs::read(root.join("comments")).unwrap();
        if index == 0 {
            save(
                "comments",
                json!([{"id":12,"user":{"login":"spilist"},
                "body":format!("Independent review · Ready\nReviewed head: {head}\nBase: {base}\n\n**Blocker** late finding")}]),
            );
        }
        w.start();
        if index == 0 {
            wait(&root, "late blocker held", || {
                fs::read_to_string(root.join("server.stderr"))
                    .unwrap_or_default()
                    .contains("late finding")
            });
            assert!(hold.exists());
            assert!(!w.store.join("landing-install.json").exists());
            fs::write(root.join("comments"), comments).unwrap();
        }
        wait(&root, "old push held", || {
            fs::read_to_string(root.join("server.stderr"))
                .unwrap_or_default()
                .contains("No matching Verify push")
        });
        assert!(hold.exists());
        assert_ne!(fs::read_to_string(&revision).ok(), Some(merged.clone()));
        assert_eq!(branches().lines().count(), index + 1);
        let sent: Value = serde_json::from_slice(&fs::read(root.join("sent")).unwrap()).unwrap();
        assert_eq!(sent["sha"], head);
        green(&merged);
        wait(&root, "installation", || {
            !hold.exists() && fs::read_to_string(&revision).ok() == Some(merged.clone())
        });
        assert_eq!(git(&["rev-parse", "main"]), merged);
        for file in ["created", "sent"] {
            fs::remove_file(root.join(file)).unwrap();
        }
        base = merged;
    }
    assert!(repo.join("first").exists() && repo.join("second").exists());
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
