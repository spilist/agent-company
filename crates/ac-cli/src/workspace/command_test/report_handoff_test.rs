use super::*;

fn git(repo: &std::path::Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .current_dir(repo)
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?}: {output:?}");
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

fn commit_in(repo: &std::path::Path, name: &str) -> String {
    std::fs::write(repo.join(name), name).unwrap();
    git(repo, &["add", name]);
    git(
        repo,
        &[
            "-c",
            "user.name=Worker",
            "-c",
            concat!("user.email=worker@", "example.test"),
            "commit",
            "-qm",
            name,
        ],
    );
    git(repo, &["rev-parse", "HEAD"])
}

#[test]
fn concurrent_members_sharing_a_session_name_each_record_a_report_without_moving_another_handoff() {
    let w = Workspace::new();
    w.open();
    w.apply(
        "second-open",
        "commander",
        json!({"operation":"open","title":"Second work","body":"Second work.","requirements":"Do the second work.","session":"worker-a","consumer":"commander"}),
    );
    let tasks = ["ws-request-task", "ws-second-open-task"];
    let handoffs: Vec<String> = tasks
        .iter()
        .enumerate()
        .map(|(n, task)| {
            let taken = w.apply(
                &format!("take-{n}"),
                "worker-a",
                json!({"operation":"take","task":task,"expected":w.basis_for(task)}),
            );
            taken["result"]["handoff"].as_str().unwrap().to_owned()
        })
        .collect();
    assert_eq!(
        handoffs,
        [
            "worker/worker-a@ws-request-task",
            "worker/worker-a@ws-second-open-task"
        ]
    );

    let root = w.directory.path().join("git");
    let origin = root.join("origin");
    std::fs::create_dir_all(&origin).unwrap();
    git(&origin, &["init", "-q", "--bare", "-b", "main"]);
    let shared = root.join("shared");
    let path = |p: &std::path::Path| p.to_str().unwrap().to_owned();
    git(&root, &["clone", "-q", &path(&origin), &path(&shared)]);
    commit_in(&shared, "base");
    git(&shared, &["push", "-q", "origin", "HEAD:refs/heads/main"]);
    git(&shared, &["switch", "-qc", "worker/worker-a"]);
    let held = commit_in(&shared, "held");
    git(&shared, &["push", "-q", "origin", "worker/worker-a"]);
    git(&shared, &["switch", "-q", "--detach", "main"]);
    let mut commits = Vec::new();
    for (n, handoff) in handoffs.iter().enumerate() {
        let tree = root.join(format!("slot-{n}"));
        git(
            &shared,
            &["worktree", "add", "-q", "-b", handoff, &path(&tree), "main"],
        );
        commits.push(commit_in(&tree, &format!("work-{n}")));
    }
    for (n, handoff) in handoffs.iter().enumerate() {
        git(
            &root.join(format!("slot-{n}")),
            &["push", "-q", "origin", handoff],
        );
    }
    let primary = root.join("primary");
    git(&root, &["clone", "-q", &path(&origin), &path(&primary)]);
    std::fs::write(
        w.directory.path().join("repositories.json"),
        json!({"ac": primary}).to_string(),
    )
    .unwrap();
    std::fs::remove_file(w.store.join("report-commit-fixture")).unwrap();

    let report = |task: &str, n: usize, commit: &str| json!({"operation":"report","task":task,"expected":w.basis_for(task),"sortie":format!("ws-take-{n}"),"summary":"Delivered.","evidence":[{"reference":"test","observation":"Result observed."}],"commit":commit});
    w.reject("crossed", "worker-a", report(tasks[0], 0, &commits[1]));
    w.reject("shared-ref", "worker-a", report(tasks[0], 0, &held));
    for (n, task) in tasks.iter().enumerate() {
        w.apply(
            &format!("report-{n}"),
            "worker-a",
            report(task, n, &commits[n]),
        );
    }
    let view = w.show();
    for (n, task) in tasks.iter().enumerate() {
        let recorded = view["journal"]["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == *task)
            .unwrap();
        assert_eq!(recorded["state"]["phase"], "reported");
        assert_eq!(recorded["reports"][0]["commit"], commits[n]);
    }
    let tips = |repo: &std::path::Path, prefix: &str| {
        git(
            repo,
            &[
                "for-each-ref",
                "--format=%(refname:lstrip=2) %(objectname)",
                prefix,
            ],
        )
    };
    let expected = format!(
        "worker/worker-a {held}\n{} {}\n{} {}",
        handoffs[0], commits[0], handoffs[1], commits[1]
    );
    assert_eq!(tips(&origin, "refs/heads/worker"), expected);
    assert_eq!(tips(&shared, "refs/heads/worker"), expected);
}
