use super::{Pair, Path, Result, Value, fs, json};
use crate::workspace::{Result as WorkspaceResult, look, store};
use std::process::Command;

enum CaptureFailure {
    Unavailable(String),
    Invalid(Box<dyn std::error::Error>),
}

impl CaptureFailure {
    fn unavailable(error: impl std::fmt::Display) -> Self {
        Self::Unavailable(error.to_string())
    }

    fn invalid(error: impl std::fmt::Display) -> Self {
        Self::Invalid(error.to_string().into())
    }
}

fn seed(root: &Path) -> Result<()> {
    let engine = ac_agents::ids().next().ok_or("Missing fixture engine")?;
    for (key, command) in [
        (
            "reader",
            json!({"operation":"register","session":"reader","engine":engine,"provider_session":"fixture-reader","label":"Reader"}),
        ),
        (
            "goal",
            json!({"operation":"open","title":"First use","body":"Check the workspace on a phone.","requirements":"1. The board fits the screen.\n2. Links are readable.","consumer":"commander","session":"reader","repository":"ac"}),
        ),
    ] {
        let request =
            serde_json::from_value(json!({"actor":"commander","key":key,"command":command}))?;
        store::apply(root, &request, "screen_fixture")?;
    }
    Ok(())
}

fn run(root: &Path, program: &str, args: &[&str]) -> WorkspaceResult<()> {
    let mut command = Command::new(program);
    command.current_dir(root).args(args);
    let limit = std::time::Duration::from_secs(900);
    super::super::bounded_diagnostic_for(command, &[], limit)
        .map_err(|e| format!("Screen build failed at {program} {}. {e}", args[0]))?;
    Ok(())
}

fn bounded_line(root: &Path, args: &[&str]) -> WorkspaceResult<String> {
    let mut command = Command::new("git");
    command.current_dir(root).args(args);
    let output =
        super::super::bounded_diagnostic_for(command, &[], std::time::Duration::from_secs(120))
            .map_err(|error| format!("Screen build checkout failed: {error}"))?;
    Ok(String::from_utf8(output)?.trim().to_owned())
}

// Build in the comparison's own clone so the queue never waits for a work slot.
fn build(root: &Path, out: &Path, side: &str) -> std::result::Result<(), CaptureFailure> {
    // The checkout stays on this revision until both builds have ended.
    let args = [
        "build",
        "--quiet",
        "--locked",
        "--bin",
        "ac",
        "--target-dir",
        "target",
    ];
    std::thread::scope(|scope| -> Result<()> {
        let cli = scope.spawn(|| run(root, "cargo", &args).map_err(|e| e.to_string()));
        let web = [&["ci", "--ignore-scripts"][..], &["run", "workspace"]]
            .into_iter()
            .try_for_each(|cmd| run(&root.join("web"), "npm", cmd));
        cli.join().map_err(|_| "Screen build worker panicked")??;
        web
    })
    .map_err(CaptureFailure::unavailable)?;
    let html = fs::read_to_string(root.join("web/dist/workspace/index.html"))
        .map_err(|error| {
            use std::io::ErrorKind::{InvalidData, IsADirectory, NotADirectory, NotFound};
            let reason = format!("Screen {side} build succeeded but web/dist/workspace/index.html could not be read: {error}");
            if side == "after" && matches!(error.kind(), NotFound | NotADirectory | IsADirectory | InvalidData) {
                CaptureFailure::invalid(reason)
            } else {
                CaptureFailure::unavailable(reason)
            }
        })?;
    if !html.contains("</head>") {
        let reason =
            format!("Screen {side} build succeeded but index.html is missing its page head");
        return Err(if side == "after" {
            CaptureFailure::invalid(reason)
        } else {
            CaptureFailure::unavailable(reason)
        });
    }
    stage(root, out, &html).map_err(CaptureFailure::unavailable)
}

fn stage(root: &Path, out: &Path, html: &str) -> WorkspaceResult<()> {
    fs::create_dir(out)?;
    fs::copy(root.join("target/debug/ac"), out.join("ac"))?;
    let assets = out.join("workspace");
    fs::rename(root.join("web/dist/workspace"), &assets)?;
    let index = assets.join("index.html");
    let (before, after) = html
        .split_once("</head>")
        .ok_or("Missing workspace page head")?;
    fs::write(
        assets.join("capture-motion.css"),
        "* { animation-duration: 0s !important; transition-duration: 0s !important; }",
    )?;
    fs::write(
        index,
        format!(
            r#"{before}<link rel="stylesheet" href="/agent-company/capture-motion.css"></head>{after}"#
        ),
    )?;
    Ok(())
}

pub fn capture(merge: &str) -> Result<Value> {
    if !super::super::oid(merge) || !Path::new(".git").is_dir() {
        return Err("Use a full merge commit ID in the primary checkout".into());
    }
    let repo = std::env::current_dir()?;
    let ids = bounded_line(&repo, &["show", "-s", "--format=%H %P %T", merge])?;
    let [actual, base, head, tree] = &*ids.split_whitespace().collect::<Vec<_>>() else {
        return Err("Fetch the two-parent merge commit first".into());
    };
    if *actual != merge {
        return Err("Unexpected merge identity".into());
    }
    let pair = Pair {
        base,
        head,
        merge,
        tree,
    };
    let git = repo.join(".git");
    let _lock = super::lock(&git, &pair)?;
    let recorded = super::invalid::read(&git, &pair)?;
    match compare(&repo, &pair, false) {
        Ok(evidence) => {
            super::invalid::clear(&git, &pair)?;
            Ok(evidence)
        }
        Err(CaptureFailure::Unavailable(_)) if recorded.is_some() => Err(recorded.unwrap().into()),
        Err(CaptureFailure::Unavailable(reason)) => super::unavailable_locked(&git, &pair, &reason),
        Err(CaptureFailure::Invalid(error)) => {
            super::invalid::write(&git, &pair, &error.to_string())?;
            Err(error)
        }
    }
}

pub(in crate::workspace::landing) fn prepare(git: &Path, number: u64, pair: &Pair) -> Result<()> {
    let repo = git.parent().ok_or("Missing primary checkout")?;
    super::super::serial::fetch_ref(repo, &format!("refs/pull/{number}/merge"))?;
    let ids = bounded_line(repo, &["show", "-s", "--format=%H %P %T", "FETCH_HEAD"])?;
    if ids != [pair.merge, pair.base, pair.head, pair.tree].join(" ") {
        return Err("Fetched merge, parents or tree differ from Verify".into());
    }
    let _lock = super::lock(git, pair)?;
    let recorded = super::invalid::read(git, pair)?;
    match compare(repo, pair, true) {
        Ok(_) => super::invalid::clear(git, pair)?,
        Err(CaptureFailure::Unavailable(_)) if recorded.is_some() => {
            return Err(recorded.unwrap().into());
        }
        Err(CaptureFailure::Unavailable(reason)) => {
            super::unavailable_locked(git, pair, &reason)?;
        }
        Err(CaptureFailure::Invalid(error)) => {
            super::invalid::write(git, pair, &error.to_string())?;
            return Err(error);
        }
    }
    Ok(())
}

// Lock only admission. A completed rename frees a place without discarding evidence.
fn admit(parent: &Path, merge: &str) -> Result<tempfile::TempDir> {
    let lock = fs::File::open(parent)?;
    lock.lock()?;
    let dir = parent.join(merge);
    if dir.try_exists()? {
        return Err(format!("Inspect existing evidence at {}", dir.display()).into());
    }
    let mut busy = Vec::new();
    for entry in fs::read_dir(parent)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let name = entry.file_name();
        if name.to_str().is_some_and(super::super::oid)
            && entry.path().join("screens.json").is_file()
        {
            continue;
        }
        busy.push(name.to_string_lossy().into_owned());
    }
    if !super::generated::capture_room(busy.len() as u64) {
        return Err(format!(
            "No comparison slot under .git/ac-screens. Wait or inspect unfinished directories: {}",
            busy.join(", ")
        )
        .into());
    }
    Ok(tempfile::Builder::new()
        .prefix(&format!("{merge}."))
        .tempdir_in(parent)?)
}

fn compare(
    repo: &Path,
    pair: &Pair,
    automatic: bool,
) -> std::result::Result<Value, CaptureFailure> {
    let parent = repo.join(".git/ac-screens");
    fs::create_dir_all(&parent).map_err(CaptureFailure::unavailable)?;
    let dir = parent.join(pair.merge);
    let out = admit(&parent, pair.merge).map_err(CaptureFailure::unavailable)?;
    let out_path = out
        .path()
        .canonicalize()
        .map_err(CaptureFailure::unavailable)?;
    let work = repo.join(".git/ac-screen-work");
    fs::create_dir_all(&work).map_err(CaptureFailure::unavailable)?;
    let tmp = tempfile::tempdir_in(&work).map_err(CaptureFailure::unavailable)?;
    let root = tmp
        .path()
        .canonicalize()
        .map_err(CaptureFailure::unavailable)?;
    let store = root.join("seed");

    let repository = root.join("repository");
    fs::create_dir(&repository).map_err(CaptureFailure::unavailable)?;
    fs::write(repository.join("README.md"), "First use\n").map_err(CaptureFailure::unavailable)?;
    let repositories = root.join("repositories.json");
    fs::write(&repositories, json!({"ac":repository}).to_string())
        .map_err(CaptureFailure::unavailable)?;
    let source = root.join("source");
    let origin = repo
        .to_str()
        .ok_or("The checkout path must be UTF-8")
        .map_err(CaptureFailure::unavailable)?;
    bounded_line(&root, &["clone", "-q", "-n", "--shared", origin, "source"])
        .map_err(CaptureFailure::unavailable)?;
    let mut baseline_failure = None;
    for (side, revision) in [("before", pair.base), ("after", pair.merge)] {
        let output = source.join("web/dist/workspace");
        if output.exists() {
            fs::remove_dir_all(&output).map_err(CaptureFailure::unavailable)?;
        }
        let result = bounded_line(&source, &["checkout", "-q", "-f", "--detach", revision])
            .map_err(CaptureFailure::unavailable)
            .and_then(|_| build(&source, &root.join(side), side));
        if let Err(failure) = result {
            if side == "after" {
                return Err(failure);
            }
            baseline_failure = Some(match failure {
                CaptureFailure::Unavailable(reason) => reason,
                CaptureFailure::Invalid(error) => error.to_string(),
            });
        }
    }
    seed(&store).map_err(CaptureFailure::unavailable)?;
    let prepared = root.join("prepared");
    fs::create_dir(&prepared).map_err(CaptureFailure::unavailable)?;
    for side in ["before", "after"] {
        if side == "before" && baseline_failure.is_some() {
            continue;
        }
        let checkout = root.join(side);
        let captured = tempfile::tempdir_in(&root)
            .map_err(CaptureFailure::unavailable)
            .and_then(|scratch| {
                look::serve_and_capture_evidence(
                    &store,
                    &checkout.join("ac"),
                    &checkout.join("workspace"),
                    &prepared.join(side),
                    scratch.path(),
                    Some(look::Fixture {
                        repositories: &repositories,
                        checkout: repo,
                        automatic,
                    }),
                )
                .map_err(|error| match error {
                    look::CaptureFailure::Unavailable(error) => CaptureFailure::Unavailable(error),
                    look::CaptureFailure::Invalid(error) => CaptureFailure::invalid(error),
                })
            })
            .and_then(|_| {
                super::validate_side(&prepared.join(side)).map_err(CaptureFailure::invalid)
            })
            .and_then(|_| {
                super::bind_side(&prepared.join(side), pair, side).map_err(CaptureFailure::invalid)
            })
            .and_then(|_| {
                fs::rename(prepared.join(side), out_path.join(side))
                    .map_err(CaptureFailure::invalid)
            });
        if let Err(failure) = captured {
            if side == "before" {
                baseline_failure = Some(match failure {
                    CaptureFailure::Unavailable(reason) => reason,
                    CaptureFailure::Invalid(error) => error.to_string(),
                });
                continue;
            }
            if out_path.join("before").is_dir()
                && let CaptureFailure::Unavailable(reason) = failure
            {
                let _ = tmp.close();
                let evidence = json!({
                    "base":pair.base,
                    "head":pair.head,
                    "merge":pair.merge,
                    "tree":pair.tree,
                    "outcome":"capture unavailable",
                    "reason":reason,
                    "retained":"before",
                });
                fs::write(
                    out_path.join("screens.json"),
                    serde_json::to_vec_pretty(&evidence).map_err(CaptureFailure::invalid)?,
                )
                .map_err(CaptureFailure::invalid)?;
                fs::rename(out.path(), &dir).map_err(CaptureFailure::invalid)?;
                return Err(CaptureFailure::Unavailable(reason));
            }
            return Err(failure);
        }
    }
    if let Some(reason) = baseline_failure {
        return Err(CaptureFailure::Unavailable(format!(
            "Baseline capture unavailable: {reason}"
        )));
    }
    let evidence = super::record(&out_path, pair).map_err(CaptureFailure::invalid)?;
    let _ = tmp.close();
    fs::rename(out.path(), &dir).map_err(CaptureFailure::invalid)?;
    Ok(json!({
        "directory": dir.strip_prefix(repo).map_err(CaptureFailure::unavailable)?,
        "screens":evidence
    }))
}

#[test]
fn two_callers_share_one_remaining_place() {
    let root = tempfile::tempdir().unwrap();
    let parent = root.path();
    let missing = "a".repeat(40);
    fs::create_dir(parent.join(&missing)).unwrap();
    assert!(admit(parent, &missing).is_err());
    fs::write(parent.join("notes"), "").unwrap();
    let first = admit(parent, "one").unwrap();
    fs::write(first.path().join("screens.json"), "{}").unwrap();
    let _second = admit(parent, "two").unwrap();
    let barrier = std::sync::Barrier::new(2);
    let attempt = || {
        barrier.wait();
        admit(parent, "next").map_err(|e| e.to_string())
    };
    let (a, b) = std::thread::scope(|scope| {
        let other = scope.spawn(attempt);
        (attempt(), other.join().unwrap())
    });
    let (Ok(last), Err(reason)) = (if a.is_ok() { (a, b) } else { (b, a) }) else {
        panic!("exactly one caller must get the last place");
    };
    assert!(reason.contains(&missing) && reason.contains("one.") && reason.contains("two."));
    assert_eq!(fs::read_dir(parent).unwrap().count(), 5);
    last.close().unwrap();
    admit(parent, "resumed").unwrap();
}

#[test]
fn unavailable_publication_waits_for_the_merge_capture_owner() {
    let root = tempfile::tempdir().unwrap();
    let base = "1".repeat(40);
    let head = "2".repeat(40);
    let merge = "3".repeat(40);
    let tree = "4".repeat(40);
    let pair = super::Pair {
        base: &base,
        head: &head,
        merge: &merge,
        tree: &tree,
    };
    let expected = super::fixture(root.path(), &pair, false).unwrap();
    let held = super::lock(root.path(), &pair).unwrap();
    let path = root.path().to_owned();
    let (tx, rx) = std::sync::mpsc::channel();
    let caller = std::thread::spawn(move || {
        let base = "1".repeat(40);
        let head = "2".repeat(40);
        let merge = "3".repeat(40);
        let tree = "4".repeat(40);
        let pair = super::Pair {
            base: &base,
            head: &head,
            merge: &merge,
            tree: &tree,
        };
        tx.send(
            super::unavailable_for(&path, &pair, "browser unavailable")
                .map_err(|error| error.to_string()),
        )
        .unwrap();
    });
    assert!(
        rx.recv_timeout(std::time::Duration::from_millis(50))
            .is_err()
    );
    drop(held);
    let preserved = rx
        .recv_timeout(std::time::Duration::from_secs(2))
        .unwrap()
        .unwrap();
    caller.join().unwrap();
    assert_eq!(preserved, expected);
}

#[cfg(unix)]
#[test]
fn failed_work_cleanup_stays_outside_published_evidence() {
    use std::os::unix::fs::PermissionsExt;

    let root = tempfile::tempdir().unwrap();
    let git = root.path().join(".git");
    let captures = git.join("ac-screens");
    let work_parent = git.join("ac-screen-work");
    fs::create_dir_all(&captures).unwrap();
    fs::create_dir_all(&work_parent).unwrap();
    let work = tempfile::tempdir_in(&work_parent).unwrap();
    let locked = work.path().join("locked");
    fs::create_dir(&locked).unwrap();
    fs::write(locked.join("unfinished"), "still here").unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o500)).unwrap();
    drop(work);
    assert!(locked.exists());

    let base = "1".repeat(40);
    let head = "2".repeat(40);
    let merge = "3".repeat(40);
    let tree = "4".repeat(40);
    let pair = super::Pair {
        base: &base,
        head: &head,
        merge: &merge,
        tree: &tree,
    };
    let out = admit(&captures, &merge).unwrap();
    let evidence = json!({
        "base":base,
        "head":head,
        "merge":merge,
        "tree":tree,
        "outcome":"capture unavailable",
        "reason":"browser unavailable",
    });
    fs::write(
        out.path().join("screens.json"),
        serde_json::to_vec_pretty(&evidence).unwrap(),
    )
    .unwrap();
    fs::rename(out.path(), captures.join(&merge)).unwrap();
    assert_eq!(super::read(&git, &pair, true).unwrap(), evidence);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
}

#[test]
fn unavailable_capture_does_not_accept_loss_of_its_retained_side() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let (base, head, merge, tree) = (
        "1".repeat(40),
        "2".repeat(40),
        "3".repeat(40),
        "4".repeat(40),
    );
    let pair = super::Pair {
        base: &base,
        head: &head,
        merge: &merge,
        tree: &tree,
    };
    super::fixture(dir, &pair, false).unwrap();
    let root = dir.join("ac-screens").join(&merge);
    let unavailable = json!({
        "base":base,"head":head,"merge":merge,"tree":tree,
        "outcome":"capture unavailable","reason":"after browser failed",
        "retained":"before",
    });
    fs::write(root.join("screens.json"), unavailable.to_string()).unwrap();
    fs::remove_dir_all(root.join("after")).unwrap();
    fs::remove_dir_all(root.join("before")).unwrap();
    let error = super::read(dir, &pair, true).unwrap_err().to_string();
    assert!(
        error.contains("Retained before photographs are missing"),
        "{error}"
    );
}
