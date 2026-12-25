#![cfg(unix)]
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
        // The configured slot root is reached through an ordinary link, as a home can be.
        fs::create_dir(root.path().join("real")).unwrap();
        std::os::unix::fs::symlink("real", root.path().join("slots")).unwrap();
        let fixture = Self { root };
        fixture.repository("project");
        fixture
    }

    fn repository(&self, name: &str) -> PathBuf {
        let path = self.root.path().join(name);
        fs::create_dir(&path).unwrap();
        git(&path, &["init", "--quiet", "--initial-branch=main"]);
        fs::write(path.join(".gitignore"), "cache/\n/target/\n/.tools\n").unwrap();
        fs::write(path.join("source.txt"), "first\n").unwrap();
        git(&path, &["add", "--all"]);
        git(&path, &["commit", "--quiet", "--message", "First"]);
        git(&path, &["config", "status.showUntrackedFiles", "no"]);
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
            .env("XDG_STATE_HOME", self.root.path().join("state"))
            .env("AC_SLOT_COUNT", "2")
            .env("AC_SLOT_MEGABYTES", "2")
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
}

#[path = "command_test/builds.rs"]
mod builds;
#[path = "command_test/trust.rs"]
mod trust;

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
    assert!(fixture.refused(&["release", token]).contains("stray.txt"));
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
}

#[test]
fn an_oversized_slot_keeps_independent_builds_only_when_they_fit() {
    let fixture = Fixture::new();
    let release = |claim: &Value| {
        let released = fixture.ok(&["release", claim["token"].as_str().unwrap()]);
        assert_eq!(released["caches_dropped"], true);
    };
    let claimed = fixture.claim("worker");
    let tree = path(&claimed["tree"]);
    fs::create_dir(tree.join("target")).unwrap();
    fs::write(tree.join("target/out"), vec![0; 3 * 1024 * 1024]).unwrap();
    fs::create_dir(tree.join("cache")).unwrap();
    fs::write(tree.join("cache/built"), "warm").unwrap();
    release(&claimed);

    let next = fixture.claim("next");
    assert_eq!(path(&next["tree"]), tree);
    assert!(!tree.join("target").exists());
    assert_eq!(fs::read(tree.join("cache/built")).unwrap(), b"warm");
    fs::write(tree.join("cache/built"), vec![0; 3 * 1024 * 1024]).unwrap();
    let sealed = tree.join(".tools/context-generations/gen.a");
    fs::create_dir_all(&sealed).unwrap();
    fs::write(sealed.join("ac-context"), "").unwrap();
    let read_only = std::os::unix::fs::PermissionsExt::from_mode(0o555);
    fs::set_permissions(&sealed, read_only).unwrap();
    release(&next);
    assert!(!tree.join(".tools").exists());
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
}

#[test]
fn a_held_slot_is_never_taken_and_an_earlier_record_is_read() {
    let fixture = Fixture::new();
    let first = fixture.claim("first worker");
    let second = fixture.claim("second worker");
    assert_eq!(second["slot"], 2);
    let record = fixture.slots().join("state.json");
    let mut state: Value = serde_json::from_slice(&fs::read(&record).unwrap()).unwrap();
    for slot in state["slots"].as_array_mut().unwrap() {
        slot["holder"]["deadline"] = 1.into();
        slot["repository"] = "/earlier".into();
    }
    fs::write(record, serde_json::to_vec(&state).unwrap()).unwrap();
    fs::write(path(&first["tree"]).join("source.txt"), "unfinished\n").unwrap();
    let refusal = fixture.refused(&["claim", fixture.project().to_str().unwrap(), "third"]);
    assert!(
        refusal.contains("first worker") && refusal.contains("second worker"),
        "{refusal}"
    );
    let listed = fixture.ok(&["list"]);
    assert_eq!(listed["slots"][0]["token"], first["token"]);
    let seen = listed["slots"][1]["token"].as_str().unwrap();
    assert!(fixture.refused(&["release", "1.1"]).contains("source.txt"));
    fixture.ok(&["release", seen]);
    let third = fixture.claim("third");
    assert_eq!(third["slot"], 2);
    assert!(fixture.refused(&["release", seen]).contains("no longer"));
    for refused in [
        &["release", "0.1"][..],
        &["release", "9.1"],
        &["release", "1"],
    ] {
        fixture.refused(refused);
    }
}

#[test]
fn a_slot_moves_to_another_repository_and_back() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let fixture = Fixture::new();
    let other = fixture.repository("other");
    fs::write(other.join("only-here.txt"), "other\n").unwrap();
    git(&other, &["add", "--all"]);
    git(&other, &["commit", "--quiet", "--message", "Other"]);
    let first = fixture.claim("worker");
    // A sealed context hook, as the launcher publishes it, and a sealed one outside the slot.
    let outside = fixture.root.path().join("outside");
    let foreign = outside.join("context-generations/gen.c");
    fs::create_dir_all(&foreign).unwrap();
    fs::write(foreign.join("ac-context"), "kept\n").unwrap();
    let tools = path(&first["tree"]).join(".tools");
    let sealed = tools.join("context-generations/gen.a");
    fs::create_dir_all(&sealed).unwrap();
    fs::write(sealed.join("ac-context"), "").unwrap();
    std::os::unix::fs::symlink(&foreign, tools.join("context-generations/gen.b")).unwrap();
    std::os::unix::fs::symlink("context-generations/gen.a", tools.join("context-current")).unwrap();
    for dir in [&sealed, &foreign] {
        fs::set_permissions(dir, fs::Permissions::from_mode(0o555)).unwrap();
    }
    let untouched = || {
        assert_eq!(fs::metadata(&foreign).unwrap().mode() & 0o777, 0o555);
        assert_eq!(fs::read(foreign.join("ac-context")).unwrap(), b"kept\n");
    };
    fixture.ok(&["release", first["token"].as_str().unwrap()]);
    let moved = fixture.ok(&["claim", other.to_str().unwrap(), "worker"]);
    assert_eq!(moved["slot"], 1);
    assert!(path(&moved["tree"]).join("only-here.txt").exists());
    assert!(!tools.exists());
    untouched();
    // Nothing below the slot root is followed, not even a whole `.tools` link.
    std::os::unix::fs::symlink(&outside, path(&moved["tree"]).join(".tools")).unwrap();
    fixture.ok(&["release", moved["token"].as_str().unwrap()]);
    let back = fixture.claim("third worker");
    assert_eq!(back["slot"], 1);
    assert!(!path(&back["tree"]).join("only-here.txt").exists());
    assert_eq!(
        git(&fixture.project(), &["worktree", "list"])
            .lines()
            .count(),
        2
    );
    untouched();
    fs::set_permissions(&foreign, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn a_damaged_worktree_or_a_failed_claim_does_not_block_its_slot() {
    use std::os::unix::fs::PermissionsExt;
    let fixture = Fixture::new();
    fs::create_dir_all(fixture.slots().join("1")).unwrap();
    let directory = fixture.slots().join("1");
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o500)).unwrap();
    assert_eq!(fixture.claim("fallback")["slot"], 2);
    assert_eq!(fixture.ok(&["list"])["slots"][0]["prepare_failed"], true);
    let failed = fixture.refused(&["claim", fixture.project().to_str().unwrap(), "worker"]);
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(failed.contains("stays free"), "{failed}");

    let second = fixture.claim("second worker");
    assert_eq!(second["token"], "1.1");
    assert_eq!(fixture.ok(&["list"])["slots"][0]["prepare_failed"], false);
    fs::rename(fixture.project(), fixture.root.path().join("moved")).unwrap();
    let token = second["token"].as_str().unwrap();
    assert!(fixture.refused(&["release", token]).contains("--discard"));
    fixture.ok(&["release", token, "--discard"]);
    let other = fixture.repository("other");
    let next = fixture.ok(&["claim", other.to_str().unwrap(), "worker"]);
    assert_eq!(next["slot"], 1);

    // A sealed folder that a tool left in .worker survives release; the next claim skips that slot.
    // Its ignore file survives too, so `git clean` passes over it and only the removal can fail.
    let worker = path(&next["tree"]).join(".worker");
    let sealed = worker.join("probe-tools/context-generations/gen.X");
    fs::create_dir_all(&sealed).unwrap();
    fs::write(worker.join(".gitignore"), "*\n").unwrap();
    fs::write(sealed.join("ac-context"), "").unwrap();
    for folder in [&sealed, &worker] {
        fs::set_permissions(folder, fs::Permissions::from_mode(0o555)).unwrap();
    }
    fixture.ok(&["release", next["token"].as_str().unwrap(), "--discard"]);
    fixture.ok(&["release", "2.1", "--discard"]);
    let claim = |owner: &str, count: &str| {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["slot", "claim", other.to_str().unwrap(), owner])
            .env("AC_SLOTS", fixture.slots())
            .env("XDG_STATE_HOME", fixture.root.path().join("state"))
            .env("AC_SLOT_COUNT", count)
            .output()
            .unwrap()
    };
    let token =
        |output: Output| serde_json::from_slice::<Value>(&output.stdout).unwrap()["token"].clone();
    assert_eq!(token(claim("skips", "2")), "2.2");
    assert_eq!(fixture.ok(&["list"])["slots"][0]["prepare_failed"], true);
    for folder in [&worker, &sealed] {
        fs::set_permissions(folder, fs::Permissions::from_mode(0o755)).unwrap();
    }
    assert_eq!(token(claim("heals", "2")), "1.3");
    let list = fixture.ok(&["list"]);
    assert_eq!(list["slots"][0]["prepare_failed"], false);
    assert_eq!(list["slots"][1]["token"], "2.2");

    // A flag shows the latest claim only, also for a slot past a smaller AC_SLOT_COUNT.
    fs::create_dir_all(fixture.slots().join("3")).unwrap();
    fs::set_permissions(fixture.slots().join("3"), fs::Permissions::from_mode(0o500)).unwrap();
    assert!(!claim("wide", "3").status.success());
    assert_eq!(fixture.ok(&["list"])["slots"][2]["prepare_failed"], true);
    fixture.ok(&["release", "2.2", "--discard"]);
    assert_eq!(token(claim("narrow", "2")), "2.3");
    assert_eq!(fixture.ok(&["list"])["slots"][2]["prepare_failed"], false);
    fs::set_permissions(fixture.slots().join("3"), fs::Permissions::from_mode(0o700)).unwrap();

    fs::write(fixture.slots().join("state.json"), "").unwrap();
    assert!(fixture.refused(&["list"]).contains("Moving it aside"));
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
                .env("XDG_STATE_HOME", fixture.root.path().join("state"))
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

#[test]
fn a_claim_refuses_a_repository_that_tracks_dot_worker() {
    let fixture = Fixture::new();
    let project = fixture.project();
    // Track .worker in the repository.
    fs::create_dir(project.join(".worker")).unwrap();
    fs::write(project.join(".worker/tracked.txt"), "keep\n").unwrap();
    git(&project, &["add", ".worker/tracked.txt"]);
    git(
        &project,
        &["commit", "--quiet", "--message", "Track worker"],
    );
    // Cleanup targets the worktree root even when the caller supplies a subdirectory.
    let nested = project.join("nested");
    fs::create_dir(&nested).unwrap();
    let output = fixture.run(&["claim", nested.to_str().unwrap(), "refused worker"]);
    assert_eq!(output.status.code(), Some(2));
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(
        said.contains("tracks .worker") || said.contains("would delete tracked"),
        "{said}"
    );
    // A clean checkout with tracked content is not returned dirty: the tracked
    // file is still there and the slot list shows no holder.
    assert_eq!(
        fs::read_to_string(project.join(".worker/tracked.txt")).unwrap(),
        "keep\n"
    );
    let listed = fixture.ok(&["list"]);
    assert!(
        listed["slots"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| s["owner"].is_null() && s["prepare_failed"] == false),
        "a refused claim holds no slot"
    );
}

#[test]
fn a_release_leaves_a_tracked_dot_worker_alone() {
    let fixture = Fixture::new();
    let first = fixture.claim("first worker");
    let tree = path(&first["tree"]);
    // Make the slot tree's .worker tracked in the tree's own history.
    fs::create_dir(tree.join(".worker")).unwrap();
    fs::write(tree.join(".worker/tracked.txt"), "keep\n").unwrap();
    git(&tree, &["switch", "--quiet", "--create", "work/tracked"]);
    git(&tree, &["add", ".worker/tracked.txt"]);
    git(
        &tree,
        &["commit", "--quiet", "--message", "Track slot worker"],
    );
    git(&tree, &["switch", "--quiet", "--detach"]);
    let token = first["token"].as_str().unwrap().to_owned();
    let out = fixture.ok(&["release", &token]);
    assert_eq!(out["released"], true);
    // Release did not delete tracked content, so the tree is not made dirty
    // by the release's cleanup.
    assert_eq!(
        fs::read_to_string(tree.join(".worker/tracked.txt")).unwrap(),
        "keep\n"
    );
    let status = git(&tree, &["status", "--porcelain"]);
    assert!(
        status.is_empty(),
        "tracked .worker should keep the tree clean, got: {status}"
    );
}

#[test]
fn a_release_drops_untracked_request_scratch_and_keeps_other_work() {
    let fixture = Fixture::new();
    let claimed = fixture.claim("worker");
    let tree = path(&claimed["tree"]);
    let token = claimed["token"].as_str().unwrap();
    fs::create_dir(tree.join(".worker")).unwrap();
    fs::write(tree.join(".worker/task.json"), "{}").unwrap();
    fs::write(tree.join(".worker-notes"), "keep\n").unwrap();
    assert!(
        fixture
            .refused(&["release", token])
            .contains(".worker-notes")
    );
    fs::remove_file(tree.join(".worker-notes")).unwrap();
    fixture.ok(&["release", token]);
    assert!(!tree.join(".worker").exists());
}
