use super::*;

pub(super) fn mark_verified(repo: &std::path::Path, commit: &str) {
    let tree = run(repo, &["rev-parse", &format!("{commit}^{{tree}}")]);
    let dir = repo.join(".git/ac-verify/receipts");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join(&tree),
        format!("{tree}\n{}\n123\n", "a".repeat(64)),
    )
    .unwrap();
}

#[test]
fn a_gate_pass_without_a_tree_verification_receipt_stays_out_and_home_shows_why() {
    let mut w = workspace();
    let root = w.directory.path().canonicalize().unwrap();
    let repo = root.join("builtin-checkout");
    let bin = root.join("builtin-bin");
    fs::create_dir_all(repo.join("tools")).unwrap();
    fs::create_dir_all(repo.join("web")).unwrap();
    fs::write(repo.join("web/playwright.config.ts"), "").unwrap();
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
    for name in ["pi", "cmdactions", "normal", "remote"] {
        git(&["switch", "-qc", name, "main"]);
        fs::write(repo.join(name), name).unwrap();
        git(&["add", name]);
        git(&["commit", "-qm", name]);
        let commit = git(&["rev-parse", "HEAD"]);
        if name == "normal" {
            mark_verified(&repo, &commit);
        }
        if name == "remote" {
            // A receipt produced in another clone arrives only as the ref its hand-off push carried.
            let tree = git(&["rev-parse", &format!("{commit}^{{tree}}")]);
            let blob = {
                let text = format!("{tree}\n{}\n123\n", "a".repeat(64));
                let file = repo.join("carried-receipt");
                fs::write(&file, text).unwrap();
                let blob = git(&["hash-object", "-w", "carried-receipt"]);
                fs::remove_file(file).unwrap();
                blob
            };
            let name = format!("refs/ac-verify/{tree}");
            git(&["update-ref", &name, &blob]);
            git(&["push", "-q", "origin", &format!("{name}:{name}")]);
            git(&["update-ref", "-d", &name]);
        }
        let task = format!("ws-{name}-task");
        w.apply(
            name,
            "commander",
            json!({"operation":"open","title":name,"body":"Queue receipt fixture","requirements":"Land the change","session":"worker-a","consumer":"commander"}),
        );
        w.apply(
            &format!("{name}-take"),
            "worker-a",
            json!({"operation":"take","task":task,"expected":w.basis_for(&task)}),
        );
        w.apply(
            &format!("{name}-report"),
            "worker-a",
            json!({"operation":"report","task":task,"expected":w.basis_for(&task),
            "sortie":format!("ws-{name}-take"),"summary":"Done","commit":commit,
            "gate":{"status":"pass","observation":if name == "remote" {"cargo xtask verify passed in another clone"} else if name == "normal" {"macOS verification scope passed: Rust format, documentation, structural and web checks; Linux-only Lean/TLA+/isolated Rust/Playwright NOT run"} else {"focused tests only, no full verify"}},
            "evidence":[{"reference":"ac:queue","observation":"routine"}]}),
        );
    }
    git(&["switch", "-q", "main"]);
    fs::write(
        root.join("repositories.json"),
        json!({"ac":repo}).to_string(),
    )
    .unwrap();
    for file in ["serial-queue", "builtin-landing"] {
        fs::write(root.join(file), "").unwrap();
    }
    w.stop();
    w.start();
    let reason = |task: &str| {
        w.show()["home"]["blocked"]
            .as_array()
            .and_then(|rows| {
                rows.iter()
                    .find(|row| row["task"] == task && row["state"] == "queue_blocked")
            })
            .and_then(|row| row["reason"].as_str().map(str::to_owned))
    };
    wait(&root, "home receipt refusal", || {
        reason("ws-pi-task").is_some_and(|text| text.contains("no verification marker"))
            && reason("ws-cmdactions-task")
                .is_some_and(|text| text.contains("no verification marker"))
    });
    wait(&root, "normal report queued", || {
        let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
        db.query_row(
            "SELECT EXISTS(SELECT 1 FROM landing_progress WHERE task='ws-normal-task')",
            [],
            |row| row.get::<_, bool>(0),
        )
        .unwrap()
    });
    // The queue takes one report at a time; the carried receipt is admitted and waits its turn.
    wait(&root, "carried receipt admitted", || {
        let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
        db.query_row(
            "SELECT EXISTS(SELECT 1 FROM workspace_verification_receipts WHERE report='ws-remote-report' AND reason IS NULL AND fingerprint IS NOT NULL)",
            [],
            |row| row.get::<_, bool>(0),
        )
        .unwrap()
    });
    assert!(reason("ws-remote-task").is_none());
    let created = fs::read_to_string(root.join("created")).unwrap_or_default();
    assert!(!created.contains("ws-pi-task"));
    assert!(!created.contains("ws-cmdactions-task"));
}
