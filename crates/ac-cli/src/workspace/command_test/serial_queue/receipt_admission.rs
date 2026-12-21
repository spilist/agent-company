use super::*;
use crate::upgrade_test::{fixture_link, installer};
use sha2::{Digest, Sha256};
use std::{
    path::Path,
    process::Stdio,
    time::{Duration, Instant},
};

pub(super) fn fixture_environment_for(os: &str, chromium: bool) -> String {
    let chromium = if chromium {
        "d".repeat(64)
    } else {
        "missing".into()
    };
    format!(
        "os={os};arch=x86_64;rustc=1.100.1;cargo=1.100.1;node=26.14.0;npm=11.21.3;lake=4.36.0;playwright=1.65.2;awiki=0.8.0;shear=1.14.1;deny=0.22.3;elan=4.5.0;tlc=936a262061c91469;nose=bbbbbbbbbbbbbbbb;env=cccccccccccccccc;bwrap=0.6.1;strace=5.16;java=17.0.21.1;chromium={chromium}"
    )
}

pub(super) fn fixture_environment() -> String {
    if cfg!(target_os = "macos") {
        fixture_environment_for("macos", true)
    } else {
        fixture_environment_for("linux", true)
    }
}

pub(super) fn fixture_scope() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos"
    } else {
        "full"
    }
}

pub(super) fn write_pins(repo: &Path) {
    fs::write(
        repo.join("rust-toolchain.toml"),
        "[toolchain]\nchannel = \"1.100.1\"\n",
    )
    .unwrap();
    fs::write(repo.join("lean-toolchain"), "leanprover/lean4:v4.36.0\n").unwrap();
    fs::write(repo.join(".node-version"), "26.14.0\n").unwrap();
    fs::create_dir_all(repo.join("tools/xtask")).unwrap();
    fs::write(
        repo.join("tools/xtask/pins.rs"),
        "pub const AWIKI: &str = \"0.8.0\";\npub const SHEAR: &str = \"1.14.1\";\npub const DENY: &str = \"0.22.3\";\npub const ELAN: &str = \"4.5.0\";\npub const TLC: &str = \"1.7.4\";\nconst TLC_SHA: &str = \"936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88\";\n",
    )
    .unwrap();
}

pub(super) fn fixture_digest(environment: &str, scope: &str) -> String {
    let keys: &[&str] = match scope {
        "full" => &[
            "os",
            "arch",
            "rustc",
            "cargo",
            "node",
            "npm",
            "lake",
            "playwright",
            "awiki",
            "shear",
            "deny",
            "elan",
            "tlc",
            "nose",
            "env",
            "bwrap",
            "strace",
            "java",
            "chromium",
        ],
        "macos" => &[
            "os",
            "arch",
            "rustc",
            "cargo",
            "node",
            "npm",
            "lake",
            "playwright",
            "awiki",
            "shear",
            "deny",
            "elan",
            "tlc",
            "nose",
            "env",
            "java",
            "chromium",
        ],
        "docs" => &[
            "os", "arch", "rustc", "cargo", "node", "awiki", "shear", "deny", "nose", "env",
        ],
        _ => &[],
    };
    let fields: Vec<(&str, &str)> = environment
        .split(';')
        .filter_map(|part| part.split_once('='))
        .filter(|(key, _)| keys.contains(key))
        .collect();
    let body = fields
        .iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join(";");
    let digest = Sha256::digest(format!("{scope}\n{body}").as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

pub(super) fn fixture_receipt_text(tree: &str) -> String {
    format!(
        "{tree}\n{}\n123\n",
        fixture_digest(&fixture_environment(), fixture_scope())
    )
}

pub(super) fn mark_verified(repo: &Path, commit: &str) {
    let tree = run(repo, &["rev-parse", &format!("{commit}^{{tree}}")]);
    let dir = repo.join(".git/ac-verify/receipts");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join(format!(
            "{tree}-{}",
            fixture_digest(&fixture_environment(), fixture_scope())
        )),
        fixture_receipt_text(&tree),
    )
    .unwrap();
}

pub(super) fn base_repo(root: &Path) -> std::path::PathBuf {
    let repo = root.join("builtin-checkout");
    let bin = root.join("builtin-bin");
    fs::create_dir_all(repo.join("tools")).unwrap();
    fs::create_dir_all(repo.join("web")).unwrap();
    fs::write(repo.join("web/playwright.config.ts"), "").unwrap();
    fs::write(
        repo.join("web/package.json"),
        "{\"devDependencies\":{\"@playwright/test\":\"1.65.2\"}}",
    )
    .unwrap();
    write_pins(&repo);
    fs::write(root.join("arrival-fixture"), "none").unwrap();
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
    repo
}

fn serial_controls(root: &Path, repo: &Path) {
    fs::write(
        root.join("repositories.json"),
        json!({"ac":repo}).to_string(),
    )
    .unwrap();
    for file in ["serial-queue", "builtin-landing", "pause-carried"] {
        fs::write(root.join(file), "").unwrap();
    }
}

pub(super) fn open_task(w: &Workspace, name: &str) -> String {
    let task = format!("ws-{name}-task");
    w.apply(
        name,
        "commander",
        json!({"operation":"open","title":"Paused lookup","body":"Queue receipt fixture","requirements":"Land the change","session":"worker-a","consumer":"commander"}),
    );
    w.apply(
        &format!("{name}-take"),
        "worker-a",
        json!({"operation":"take","task":task,"expected":w.basis_for(&task)}),
    );
    task
}

pub(super) fn report_request(task: &str, name: &str, commit: &str, expected: Value) -> Value {
    json!({"operation":"report","task":task,"expected":expected,
        "sortie":format!("ws-{name}-take"),"summary":"Done","commit":commit,
        "gate":{"status":"pass","observation":"Verified locally","environment":fixture_environment()},
        "evidence":[{"reference":"ac:queue","observation":"routine"}]})
}

fn unrelated_write_while_paused(w: &Workspace, root: &Path, key: &str) -> bool {
    let mut write = w
        .command(
            key,
            "commander",
            json!({"operation":"discuss","target":{"kind":"main"},"body":"Unrelated write while receipt lookup is paused","session":null}),
        )
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(4);
    let mut committed = false;
    while Instant::now() < deadline {
        if let Some(status) = write.try_wait().unwrap() {
            committed = status.success();
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    fs::write(root.join("carried-release"), "").unwrap();
    if !committed {
        let _ = write.kill();
    }
    let _ = write.wait();
    committed
}

fn receipt_has(root: &Path, report: &str, commit: &str, valid: bool) -> bool {
    let db = rusqlite::Connection::open(root.join("store/journal.sqlite3")).unwrap();
    let sql = if valid {
        "SELECT EXISTS(SELECT 1 FROM workspace_verification_receipts WHERE report=?1 AND commit_oid=?2 AND reason IS NULL AND fingerprint IS NOT NULL)"
    } else {
        "SELECT EXISTS(SELECT 1 FROM workspace_verification_receipts WHERE report=?1 AND commit_oid=?2 AND reason LIKE '%no verification marker%')"
    };
    db.query_row(sql, [report, commit], |row| row.get(0))
        .unwrap()
}

#[test]
fn a_gate_pass_without_a_tree_verification_receipt_stays_out_and_home_shows_why() {
    let mut w = workspace();
    let root = w.directory.path().canonicalize().unwrap();
    let repo = base_repo(&root);
    let git = |args: &[&str]| run(&repo, args);
    let mut commits = std::collections::HashMap::new();
    for name in ["pi", "cmdactions", "normal", "remote"] {
        git(&["switch", "-qc", name, "main"]);
        fs::write(repo.join(name), name).unwrap();
        git(&["add", name]);
        git(&["commit", "-qm", name]);
        let commit = git(&["rev-parse", "HEAD"]);
        commits.insert(name, commit.clone());
        if name == "normal" {
            mark_verified(&repo, &commit);
        }
        if name == "remote" {
            let tree = git(&["rev-parse", &format!("{commit}^{{tree}}")]);
            let blob = {
                let text = fixture_receipt_text(&tree);
                let file = repo.join("carried-receipt");
                fs::write(&file, text).unwrap();
                let blob = git(&["hash-object", "-w", "carried-receipt"]);
                fs::remove_file(file).unwrap();
                blob
            };
            let name = format!(
                "refs/ac-verify/{tree}-{}",
                fixture_digest(&fixture_environment(), fixture_scope())
            );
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
            "gate":{"status":"pass","observation":if name == "remote" {"cargo xtask verify passed in another clone"} else if name == "normal" {"macOS verification scope passed: Rust format, documentation, structural and web checks; Linux-only Lean/TLA+/isolated Rust/Playwright NOT run"} else {"focused tests only, no full verify"},"environment":fixture_environment()},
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
    wait(&root, "carried receipt admitted", || {
        receipt_has(&root, "ws-remote-report", &commits["remote"], true)
    });
    assert!(receipt_has(
        &root,
        "ws-normal-report",
        &commits["normal"],
        true
    ));
    assert!(reason("ws-remote-task").is_none());
    let created = fs::read_to_string(root.join("created")).unwrap_or_default();
    assert!(!created.contains("ws-pi-task"));
    assert!(!created.contains("ws-cmdactions-task"));
}

#[test]
fn a_paused_store_report_lookup_lets_an_unrelated_journal_write_commit() {
    let mut w = workspace();
    let root = w.directory.path().canonicalize().unwrap();
    let repo = base_repo(&root);
    let git = |args: &[&str]| run(&repo, args);
    git(&["switch", "-qc", "storepause", "main"]);
    fs::write(repo.join("storepause"), "storepause").unwrap();
    git(&["add", "storepause"]);
    git(&["commit", "-qm", "storepause"]);
    let commit = git(&["rev-parse", "HEAD"]);
    git(&["switch", "-q", "main"]);
    let task = open_task(&w, "store-pause");
    let expected = w.basis_for(&task);
    serial_controls(&root, &repo);
    w.stop();
    w.start();
    let credential = w.credential("worker-a");
    let token = fs::read_to_string(credential).unwrap();
    let http = w.http.clone();
    let url = format!("{}/api/commands", w.endpoint);
    let body = json!({"key":"store-pause-report","command":report_request(&task, "store-pause", &commit, expected)});
    let report = std::thread::spawn(move || {
        let response = http
            .post(&url)
            .header("Authorization", &format!("Bearer {}", token.trim()))
            .send_json(body)
            .unwrap();
        assert!(response.status().is_success(), "{}", response.status());
    });
    wait(&root, "store carried lookup paused", || {
        root.join("carried-paused").exists()
    });
    let committed = unrelated_write_while_paused(&w, &root, "unrelated-store-pause");
    report.join().unwrap();
    wait(&root, "store report refusal recorded", || {
        receipt_has(&root, "ws-store-pause-report", &commit, false)
    });
    assert!(
        committed,
        "unrelated journal write did not commit before the paused store lookup finished"
    );
}

#[test]
fn a_paused_supervisor_lookup_lets_an_unrelated_journal_write_commit() {
    let mut w = workspace();
    let root = w.directory.path().canonicalize().unwrap();
    let repo = base_repo(&root);
    let git = |args: &[&str]| run(&repo, args);
    git(&["switch", "-qc", "superpause", "main"]);
    fs::write(repo.join("superpause"), "superpause").unwrap();
    git(&["add", "superpause"]);
    git(&["commit", "-qm", "superpause"]);
    let commit = git(&["rev-parse", "HEAD"]);
    let tree = git(&["rev-parse", &format!("{commit}^{{tree}}")]);
    git(&["switch", "-q", "main"]);
    {
        let text = fixture_receipt_text(&tree);
        let file = repo.join("carried-receipt");
        fs::write(&file, text).unwrap();
        let blob = git(&["hash-object", "-w", "carried-receipt"]);
        fs::remove_file(file).unwrap();
        let name = format!(
            "refs/ac-verify/{tree}-{}",
            fixture_digest(&fixture_environment(), fixture_scope())
        );
        git(&["update-ref", &name, &blob]);
        git(&["push", "-q", "origin", &format!("{name}:{name}")]);
        git(&["update-ref", "-d", &name]);
    }
    let task = open_task(&w, "super-pause");
    let expected = w.basis_for(&task);
    w.apply(
        "super-pause-report",
        "worker-a",
        report_request(&task, "super-pause", &commit, expected),
    );
    serial_controls(&root, &repo);
    w.stop();
    w.start();
    wait(&root, "supervisor carried lookup paused", || {
        root.join("carried-paused").exists()
    });
    let committed = unrelated_write_while_paused(&w, &root, "unrelated-super-pause");
    wait(&root, "supervisor carried receipt admitted", || {
        receipt_has(&root, "ws-super-pause-report", &commit, true)
    });
    assert!(
        committed,
        "unrelated journal write did not commit before the paused supervisor lookup finished"
    );
}
