#![allow(dead_code)]
use super::super::verify_receipt::*;
use crate::workspace::verify_environment::{EnvironmentFields, Scope};
use std::fs;

fn git(repo: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(repo)
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

fn fields() -> EnvironmentFields {
    EnvironmentFields {
        os: "linux".into(),
        arch: "x86_64".into(),
        rustc: "1.100.1".into(),
        cargo: "1.100.1".into(),
        node: "26.14.0".into(),
        npm: "11.21.3".into(),
        lake: "4.36.0".into(),
        playwright: "1.65.2".into(),
        awiki: "0.8.0".into(),
        shear: "1.14.1".into(),
        deny: "0.22.3".into(),
        elan: "4.5.0".into(),
        tlc: "936a262061c91469".into(),
        nose: "bbbbbbbbbbbbbbbb".into(),
        env: "cccccccccccccccc".into(),
        bwrap: "0.6.1".into(),
        strace: "5.16".into(),
        java: "17.0.21.1".into(),
        chromium: "d".repeat(64),
    }
}

fn pins_rs() -> &'static str {
    "pub const AWIKI: &str = \"0.8.0\";\npub const SHEAR: &str = \"1.14.1\";\npub const DENY: &str = \"0.22.3\";\npub const ELAN: &str = \"4.5.0\";\npub const TLC: &str = \"1.7.4\";\nconst TLC_SHA: &str = \"936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88\";\n"
}

fn fixture() -> (tempfile::TempDir, String, String) {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    git(repo, &["init", "-qb", "main"]);
    git(repo, &["config", "user.name", "Worker"]);
    git(
        repo,
        &["config", "user.email", concat!("worker@", "example.test")],
    );
    fs::write(
        repo.join("rust-toolchain.toml"),
        "[toolchain]\nchannel = \"1.100.1\"\n",
    )
    .unwrap();
    fs::write(repo.join("lean-toolchain"), "leanprover/lean4:v4.36.0\n").unwrap();
    fs::write(repo.join(".node-version"), "26.14.0\n").unwrap();
    fs::create_dir_all(repo.join("web")).unwrap();
    fs::write(
        repo.join("web/package.json"),
        "{\"devDependencies\":{\"@playwright/test\":\"1.65.2\"}}",
    )
    .unwrap();
    fs::create_dir_all(repo.join("tools/xtask")).unwrap();
    fs::write(repo.join("tools/xtask/pins.rs"), pins_rs()).unwrap();
    git(repo, &["add", "."]);
    git(repo, &["commit", "-qm", "base"]);
    let commit = git(repo, &["rev-parse", "HEAD"]);
    let tree = git(repo, &["rev-parse", "HEAD^{tree}"]);
    (dir, commit, tree)
}

fn receipt_text(tree: &str, fields: &EnvironmentFields, scope: &str, millis: u64) -> String {
    let scope = Scope::parse(scope).unwrap();
    format!("{tree}\n{}\n{millis}\n", fields.scope_digest(scope))
}

fn write_receipt(repo: &Path, tree: &str, text: &str) {
    let dir = repo.join(".git/ac-verify/receipts");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(tree), text).unwrap();
}

#[test]
fn marker_must_match_tree_and_environment_descriptor() {
    let (dir, commit, tree) = fixture();
    let other = "b".repeat(40);
    let fields = fields();
    let repo = dir.path();
    assert_eq!(tree_for(repo, &commit).unwrap(), tree);
    assert!(matches!(marker(repo, &tree), Marker::Absent));
    write_receipt(repo, &tree, &receipt_text(&tree, &fields, "full", 123));
    let Marker::Found(found) = marker(repo, &tree) else {
        panic!("marker should be found");
    };
    assert_eq!(found.millis, 123);
    assert!(found.matches(&tree).is_ok());
    assert!(found.matches(&other).is_err());
    write_receipt(repo, &tree, &format!("{tree}\n{}\n123\n", "a".repeat(64)));
    let arbitrary = admission(repo, Some(&commit), Some(&fields.canonical()));
    assert!(arbitrary.receipt.is_none());
    assert!(arbitrary.reason.unwrap().contains("expected environment"));
    write_receipt(
        repo,
        &tree,
        &format!("{tree}\n{}\n123\nextra\n", "a".repeat(64)),
    );
    assert!(matches!(marker(repo, &tree), Marker::Invalid(_)));
    write_receipt(repo, &tree, &receipt_text(&other, &fields, "full", 123));
    let wrong = admission(repo, Some(&commit), Some(&fields.canonical()));
    assert!(wrong.receipt.is_none());
    assert!(wrong.reason.unwrap().contains("does not match report tree"));
    write_receipt(repo, &tree, &receipt_text(&tree, &fields, "full", 123));
    let accepted = admission(repo, Some(&commit), Some(&fields.canonical()));
    assert!(accepted.receipt.is_some() && accepted.reason.is_none());
    let mut stale = fields.clone();
    stale.playwright = "1.65.1".into();
    let mismatch = admission(repo, Some(&commit), Some(&stale.canonical()));
    assert!(mismatch.receipt.is_none());
    assert!(mismatch.reason.unwrap().contains("expected environment"));
    let mut old = fields.clone();
    old.playwright = "1.65.1".into();
    write_receipt(repo, &tree, &receipt_text(&tree, &old, "full", 123));
    let pin = admission(repo, Some(&commit), Some(&old.canonical()));
    assert!(pin.receipt.is_none());
    assert!(pin.reason.unwrap().contains("tree pin"));
    let absent = admission(repo, Some(&commit), None);
    assert!(
        absent
            .reason
            .unwrap()
            .contains("no expected verification environment")
    );
    write_receipt(repo, &tree, &receipt_text(&tree, &fields, "docs", 123));
    let docs = admission(repo, Some(&commit), Some(&fields.canonical()));
    assert!(docs.receipt.is_some());
    let mut docs_missing = fields.clone();
    docs_missing.playwright = "missing".into();
    docs_missing.chromium = "missing".into();
    docs_missing.lake = "missing".into();
    write_receipt(
        repo,
        &tree,
        &receipt_text(&tree, &docs_missing, "docs", 123),
    );
    assert!(
        admission(repo, Some(&commit), Some(&docs_missing.canonical()))
            .receipt
            .is_some()
    );
    fs::remove_file(repo.join(".git/ac-verify/receipts").join(&tree)).unwrap();
    let absent = admission(repo, Some(&commit), Some(&fields.canonical()));
    assert!(
        absent
            .reason
            .unwrap()
            .contains("no verification marker for tree")
    );
}

#[test]
fn macos_scope_ignores_unrun_lake_playwright_and_chromium_but_keeps_own_pins() {
    let (dir, commit, tree) = fixture();
    let repo = dir.path();
    let fields = EnvironmentFields {
        os: "macos".into(),
        arch: "aarch64".into(),
        rustc: "1.100.1".into(),
        cargo: "1.100.1".into(),
        node: "26.14.0".into(),
        npm: "11.21.3".into(),
        lake: "missing".into(),
        playwright: "missing".into(),
        awiki: "0.8.0".into(),
        shear: "1.14.1".into(),
        deny: "0.22.3".into(),
        elan: "missing".into(),
        tlc: "missing".into(),
        nose: "bbbbbbbbbbbbbbbb".into(),
        env: "cccccccccccccccc".into(),
        bwrap: "missing".into(),
        strace: "missing".into(),
        java: "missing".into(),
        chromium: "missing".into(),
    };
    write_receipt(repo, &tree, &receipt_text(&tree, &fields, "macos", 123));
    let accepted = admission(repo, Some(&commit), Some(&fields.canonical()));
    assert!(accepted.receipt.is_some(), "{:?}", accepted.reason);
    let mut macos_package = fields.clone();
    macos_package.playwright = "1.60.0".into();
    write_receipt(
        repo,
        &tree,
        &receipt_text(&tree, &macos_package, "macos", 123),
    );
    assert!(
        admission(repo, Some(&commit), Some(&macos_package.canonical()))
            .receipt
            .is_some()
    );
    let mut wrong = fields.clone();
    wrong.rustc = "1.99.0".into();
    write_receipt(repo, &tree, &receipt_text(&tree, &wrong, "macos", 123));
    let refused = admission(repo, Some(&commit), Some(&wrong.canonical()));
    assert!(refused.receipt.is_none());
    assert!(refused.reason.unwrap().contains("tree pin"));
}

fn publish(worker: &Path, tree: &str, text: &str) {
    let blob = Command::new("git")
        .current_dir(worker)
        .args(["hash-object", "-w", "--stdin"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            use std::io::Write;
            child.stdin.take().unwrap().write_all(text.as_bytes())?;
            child.wait_with_output()
        })
        .unwrap();
    let blob = String::from_utf8(blob.stdout).unwrap().trim().to_owned();
    let name = format!("refs/ac-verify/{tree}");
    git(worker, &["update-ref", &name, &blob]);
    git(
        worker,
        &["push", "-q", "-f", "origin", &format!("{name}:{name}")],
    );
}

#[test]
fn a_receipt_pushed_from_another_clone_admits_only_its_own_tree_and_environment() {
    let (hq, commit, tree) = fixture();
    let origin = tempfile::tempdir().unwrap();
    let bare = origin.path().join("origin.git");
    git(
        hq.path(),
        &["clone", "-q", "--bare", ".", bare.to_str().unwrap()],
    );
    git(
        hq.path(),
        &["remote", "add", "origin", bare.to_str().unwrap()],
    );
    let work = tempfile::tempdir().unwrap();
    let worker = work.path().join("worker");
    git(
        work.path(),
        &[
            "clone",
            "-q",
            bare.to_str().unwrap(),
            worker.to_str().unwrap(),
        ],
    );
    let fields = fields();
    let expected = fields.canonical();
    let absent = admission(hq.path(), Some(&commit), Some(&expected));
    assert!(absent.receipt.is_none());
    assert!(
        absent
            .reason
            .unwrap()
            .contains(&format!("refs/ac-verify/{tree}"))
    );
    let other = "b".repeat(40);
    publish(&worker, &tree, &receipt_text(&other, &fields, "full", 9));
    let forged = admission(hq.path(), Some(&commit), Some(&expected));
    assert!(forged.receipt.is_none());
    assert!(
        forged
            .reason
            .unwrap()
            .contains("does not match report tree")
    );
    publish(&worker, &tree, "not a receipt");
    assert!(
        admission(hq.path(), Some(&commit), Some(&expected))
            .receipt
            .is_none()
    );
    publish(&worker, &tree, &"x".repeat(600));
    let big = admission(hq.path(), Some(&commit), Some(&expected));
    assert!(big.reason.unwrap().contains("unexpected size"));
    publish(&worker, &tree, &receipt_text(&tree, &fields, "full", 123));
    let carried = admission(hq.path(), Some(&commit), Some(&expected));
    assert_eq!(carried.receipt.as_ref().map(|r| r.millis), Some(123));
    assert!(carried.reason.is_none());
    assert!(
        !hq.path().join(".git/ac-verify/receipts").exists(),
        "a carried receipt must not be copied into the checkout's own receipts"
    );
}

#[test]
fn docs_scope_does_not_require_unrun_lean_or_playwright_pins_in_the_tree() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    git(repo, &["init", "-qb", "main"]);
    git(repo, &["config", "user.name", "Worker"]);
    git(
        repo,
        &["config", "user.email", concat!("worker@", "example.test")],
    );
    fs::write(
        repo.join("rust-toolchain.toml"),
        "[toolchain]\nchannel = \"1.100.1\"\n",
    )
    .unwrap();
    fs::write(repo.join(".node-version"), "26.14.0\n").unwrap();
    fs::create_dir_all(repo.join("tools/xtask")).unwrap();
    fs::write(repo.join("tools/xtask/pins.rs"), pins_rs()).unwrap();
    git(repo, &["add", "."]);
    git(repo, &["commit", "-qm", "docs tree"]);
    let commit = git(repo, &["rev-parse", "HEAD"]);
    let tree = git(repo, &["rev-parse", "HEAD^{tree}"]);
    let fields = EnvironmentFields {
        os: "linux".into(),
        arch: "x86_64".into(),
        rustc: "1.100.1".into(),
        cargo: "1.100.1".into(),
        node: "26.14.0".into(),
        npm: "missing".into(),
        lake: "missing".into(),
        playwright: "missing".into(),
        awiki: "0.8.0".into(),
        shear: "1.14.1".into(),
        deny: "0.22.3".into(),
        elan: "missing".into(),
        tlc: "missing".into(),
        nose: "bbbbbbbbbbbbbbbb".into(),
        env: "cccccccccccccccc".into(),
        bwrap: "missing".into(),
        strace: "missing".into(),
        java: "missing".into(),
        chromium: "missing".into(),
    };
    write_receipt(repo, &tree, &receipt_text(&tree, &fields, "docs", 123));
    let accepted = admission(repo, Some(&commit), Some(&fields.canonical()));
    assert!(accepted.receipt.is_some(), "{:?}", accepted.reason);
}
