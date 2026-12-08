#![cfg(unix)]
//! What the model cannot reach: Git, the filesystem and the lock between processes.

use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

struct Fixture {
    root: tempfile::TempDir,
}

fn git(directory: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(directory)
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.test",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let fixture = Self { root };
        fixture.repository("project");
        fixture
    }

    fn repository(&self, name: &str) -> PathBuf {
        let path = self.root.path().join(name);
        fs::create_dir(&path).unwrap();
        git(&path, &["init", "--quiet", "--initial-branch=main"]);
        fs::write(path.join(".gitignore"), "cache/\n").unwrap();
        fs::write(path.join("source.txt"), "first\n").unwrap();
        git(&path, &["add", "--all"]);
        git(&path, &["commit", "--quiet", "--message", "First"]);
        path
    }

    fn project(&self) -> PathBuf {
        self.root.path().join("project")
    }

    fn slots(&self) -> PathBuf {
        self.root.path().join("slots")
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .arg("slot")
            .args(args)
            .env("AC_SLOTS", self.slots())
            .env("AC_SLOT_COUNT", "2")
            .output()
            .unwrap()
    }

    fn ok(&self, args: &[&str]) -> Value {
        let output = self.run(args);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).unwrap()
    }

    fn refused(&self, args: &[&str]) -> String {
        let output = self.run(args);
        assert_eq!(output.status.code(), Some(2));
        String::from_utf8(output.stderr).unwrap()
    }

    fn claim(&self, owner: &str) -> Value {
        self.ok(&["claim", self.project().to_str().unwrap(), owner])
    }

    /// Moves every deadline into the past, as the clock would.
    fn lapse(&self) {
        let record = self.slots().join("state.json");
        let mut state: Value = serde_json::from_slice(&fs::read(&record).unwrap()).unwrap();
        for slot in state["slots"].as_array_mut().unwrap() {
            if !slot["holder"].is_null() {
                slot["holder"]["deadline"] = 1.into();
            }
        }
        fs::write(record, serde_json::to_vec(&state).unwrap()).unwrap();
    }
}

fn path(value: &Value) -> PathBuf {
    PathBuf::from(value.as_str().unwrap())
}

#[test]
fn a_slot_is_reused_with_its_caches_and_without_the_earlier_work() {
    let fixture = Fixture::new();
    let first = fixture.claim("first worker");
    let tree = path(&first["tree"]);
    assert_eq!(first["slot"], 1);
    assert_eq!(
        fs::read_to_string(tree.join("source.txt")).unwrap(),
        "first\n"
    );
    assert_eq!(fs::read_dir(path(&first["scratch"])).unwrap().count(), 0);

    fs::create_dir(tree.join("cache")).unwrap();
    fs::write(tree.join("cache/built"), "kept").unwrap();
    fs::write(tree.join("source.txt"), "edited\n").unwrap();
    fs::write(tree.join("note.txt"), "new\n").unwrap();
    fs::write(path(&first["scratch"]).join("store"), "temporary").unwrap();
    let token = first["token"].as_str().unwrap();
    let refusal = fixture.refused(&["release", token]);
    assert!(
        refusal.contains("source.txt") && refusal.contains("--discard"),
        "{refusal}"
    );

    git(&tree, &["switch", "--quiet", "--create", "work/kept"]);
    git(&tree, &["add", "--all"]);
    git(&tree, &["commit", "--quiet", "--message", "Kept"]);
    git(&tree, &["switch", "--quiet", "--detach"]);
    fs::write(tree.join("stray.txt"), "dropped\n").unwrap();
    fs::create_dir(tree.join("nested")).unwrap();
    git(&tree.join("nested"), &["init", "--quiet"]);
    assert_eq!(
        fixture.ok(&["release", token, "--discard"])["caches_dropped"],
        false
    );
    assert!(fixture.refused(&["release", token]).contains("no longer"));

    let second = fixture.claim("second worker");
    assert_eq!(
        (&second["slot"], &second["tree"]),
        (&first["slot"], &first["tree"])
    );
    assert_ne!(second["token"], first["token"]);
    assert_eq!(
        fs::read_to_string(tree.join("source.txt")).unwrap(),
        "first\n"
    );
    assert!(!tree.join("stray.txt").exists() && !tree.join("note.txt").exists());
    assert!(!tree.join("nested").exists());
    assert_eq!(
        fs::read_to_string(tree.join("cache/built")).unwrap(),
        "kept"
    );
    assert_eq!(fs::read_dir(path(&second["scratch"])).unwrap().count(), 0);
    assert_eq!(
        git(&fixture.project(), &["show", "work/kept:note.txt"]),
        "new"
    );
    assert!(fixture.refused(&["renew", token]).contains("no longer"));
}

#[test]
fn a_released_slot_over_its_size_limit_drops_ignored_files() {
    let fixture = Fixture::new();
    let claimed = fixture.claim("worker");
    let tree = path(&claimed["tree"]);
    fs::create_dir(tree.join("cache")).unwrap();
    fs::write(tree.join("cache/built"), vec![0u8; 3 * 1024 * 1024]).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["slot", "release", claimed["token"].as_str().unwrap()])
        .env("AC_SLOTS", fixture.slots())
        .env("AC_SLOT_COUNT", "2")
        .env("AC_SLOT_MEGABYTES", "2")
        .output()
        .unwrap();
    let released: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(released["caches_dropped"], true);
    assert!(!tree.join("cache").exists() && tree.join("source.txt").exists());
}

#[test]
fn commits_on_no_branch_are_not_dropped_silently() {
    let fixture = Fixture::new();
    let claimed = fixture.claim("worker");
    let tree = path(&claimed["tree"]);
    fs::write(tree.join("source.txt"), "second\n").unwrap();
    git(&tree, &["commit", "--quiet", "--all", "--message", "Loose"]);
    let token = claimed["token"].as_str().unwrap();
    assert!(fixture.refused(&["release", token]).contains("no branch"));
    git(&tree, &["switch", "--quiet", "--create", "work/saved"]);
    fixture.ok(&["release", token]);
    git(
        &fixture.project(),
        &["branch", "--delete", "--force", "work/saved"],
    );
    assert!(fixture.run(&["claim", "--help"]).status.success());
}

#[test]
fn a_lapsed_claim_is_taken_only_when_no_slot_is_free_and_leaves_a_patch() {
    let fixture = Fixture::new();
    let first = fixture.claim("first worker");
    let second = fixture.claim("second worker");
    assert_eq!(second["slot"], 2);
    let refusal = fixture.refused(&["claim", fixture.project().to_str().unwrap(), "third"]);
    assert!(
        refusal.contains("first worker") && refusal.contains("second worker"),
        "{refusal}"
    );

    fs::write(path(&first["tree"]).join("source.txt"), "unfinished\n").unwrap();
    fs::write(path(&first["tree"]).join("draft.txt"), "untracked\n").unwrap();
    fixture.lapse();
    let third = fixture.claim("third");
    assert_eq!(third["slot"], 1);
    let patch = fs::read_to_string(path(&third["leftover"]["patch"])).unwrap();
    assert!(
        patch.contains("+unfinished") && patch.contains("+untracked"),
        "{patch}"
    );
    assert_eq!(
        fs::read_to_string(path(&third["tree"]).join("source.txt")).unwrap(),
        "first\n"
    );
    let earlier = first["token"].as_str().unwrap();
    assert!(
        fixture
            .refused(&["release", earlier, "--discard"])
            .contains("no longer")
    );
    let listed = fixture.ok(&["list"]);
    assert_eq!(listed["slots"][0]["owner"], "third");
    assert_eq!(listed["slots"][1]["lapsed"], true);
    assert_eq!(listed["slots"][1]["token"], second["token"]);
    let renewed = fixture.ok(&["renew", second["token"].as_str().unwrap(), "--hours", "1"]);
    assert_eq!(renewed["minutes_left"], 60);
    let longer = fixture.ok(&["renew", second["token"].as_str().unwrap(), "--hours", "3"]);
    let shorter = fixture.ok(&["renew", second["token"].as_str().unwrap(), "--hours", "1"]);
    assert_eq!(longer["deadline"], shorter["deadline"]);
    for refused in [
        &["renew", "0.1"][..],
        &["renew", "9.1"],
        &["renew", "1"],
        &["renew", "2.1", "--hours", "25"],
    ] {
        fixture.refused(refused);
    }
}

#[test]
fn a_slot_moves_to_another_repository_and_keeps_what_a_lapsed_claim_left() {
    let fixture = Fixture::new();
    let other = fixture.repository("other");
    fs::write(other.join("only-here.txt"), "other\n").unwrap();
    git(&other, &["add", "--all"]);
    git(&other, &["commit", "--quiet", "--message", "Other"]);
    let first = fixture.claim("worker");
    let loose = path(&first["tree"]);
    fs::write(loose.join("source.txt"), "second\n").unwrap();
    git(
        &loose,
        &["commit", "--quiet", "--all", "--message", "Loose"],
    );
    let commit = git(&loose, &["rev-parse", "HEAD"]);
    let second = fixture.claim("second worker");
    fixture.lapse();

    let moved = fixture.ok(&["claim", other.to_str().unwrap(), "worker"]);
    assert_eq!(moved["slot"], 1);
    assert!(path(&moved["tree"]).join("only-here.txt").exists());
    let reference = moved["leftover"]["reference"].as_str().unwrap();
    assert_eq!(git(&fixture.project(), &["rev-parse", reference]), commit);
    assert_eq!(
        git(&fixture.project(), &["worktree", "list"])
            .lines()
            .count(),
        2
    );

    fixture.ok(&["release", moved["token"].as_str().unwrap()]);
    fixture.ok(&["release", second["token"].as_str().unwrap()]);
    let back = fixture.claim("third worker");
    assert_eq!(back["slot"], 2, "the free slot already on the repository");
    let again = fixture.ok(&["claim", other.to_str().unwrap(), "worker"]);
    assert_eq!(again["slot"], 1);
}

#[test]
fn a_damaged_worktree_or_a_failed_claim_does_not_block_its_slot() {
    use std::os::unix::fs::PermissionsExt;
    let fixture = Fixture::new();
    let first = fixture.claim("first worker");
    let token = first["token"].as_str().unwrap();
    fixture.claim("other worker");
    fixture.lapse();
    let directory = fixture.slots().join("1");
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o500)).unwrap();
    let failed = fixture.refused(&[
        "claim",
        fixture.project().to_str().unwrap(),
        "second worker",
    ]);
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(failed.contains("free again"), "{failed}");
    assert!(fixture.refused(&["renew", token]).contains("no longer"));

    let second = fixture.claim("second worker");
    assert_eq!(second["slot"], 1);
    fs::rename(fixture.project(), fixture.root.path().join("moved")).unwrap();
    let token = second["token"].as_str().unwrap();
    assert!(fixture.refused(&["release", token]).contains("--discard"));
    fixture.ok(&["release", token, "--discard"]);
    let other = fixture.repository("other");
    assert_eq!(
        fixture.ok(&["claim", other.to_str().unwrap(), "worker"])["slot"],
        1
    );

    fs::write(fixture.slots().join("state.json"), "").unwrap();
    assert!(fixture.refused(&["list"]).contains("Move it aside"));
}

#[test]
fn simultaneous_claims_never_share_a_slot() {
    let fixture = Fixture::new();
    let project = fixture.project();
    let children: Vec<_> = (0..6)
        .map(|number| {
            Command::new(env!("CARGO_BIN_EXE_ac"))
                .args([
                    "slot",
                    "claim",
                    project.to_str().unwrap(),
                    &format!("worker {number}"),
                ])
                .env("AC_SLOTS", fixture.slots())
                .env("AC_SLOT_COUNT", "2")
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null())
                .spawn()
                .unwrap()
        })
        .collect();
    let mut slots: Vec<_> = children
        .into_iter()
        .filter_map(|child| {
            let output = child.wait_with_output().unwrap();
            let claimed: Value = serde_json::from_slice(&output.stdout).ok()?;
            claimed["slot"].as_u64()
        })
        .collect();
    slots.sort_unstable();
    assert_eq!(slots, [1, 2]);
}
