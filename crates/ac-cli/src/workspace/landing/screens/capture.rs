use super::{Pair, Path, Result, Value, fs, json};
use crate::{
    slots,
    workspace::{look, store, upgrade},
};
use std::process::{Command, Stdio};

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

fn run(root: &Path, program: &str, args: &[&str], automatic: bool) -> Result<()> {
    let mut command = Command::new(program);
    command.current_dir(root).args(args);
    if automatic {
        let limit = std::time::Duration::from_secs(900);
        super::super::bounded_for(command, &[], limit)
            .map_err(|e| format!("Screen build failed at {program} {}. {e}", args[0]))?;
        return Ok(());
    }
    if !command.stdout(Stdio::null()).status()?.success() {
        return Err(format!("Screen build failed at {:?}", command.get_program()).into());
    }
    Ok(())
}

// Build in the comparison's own clone so the queue never waits for a work slot.
fn build(root: &Path, out: &Path, automatic: bool) -> Result<()> {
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
        let cli = scope.spawn(|| run(root, "cargo", &args, automatic).map_err(|e| e.to_string()));
        let web = [&["ci", "--ignore-scripts"][..], &["run", "workspace"]]
            .into_iter()
            .try_for_each(|cmd| run(&root.join("web"), "npm", cmd, automatic));
        cli.join().map_err(|_| "Screen build worker panicked")??;
        web
    })?;
    fs::create_dir(out)?;
    fs::copy(root.join("target/debug/ac"), out.join("ac"))?;
    let assets = out.join("workspace");
    upgrade::copy(&root.join("web/dist/workspace"), &assets)?;
    let index = assets.join("index.html");
    let html = fs::read_to_string(&index)?;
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
    let ids = slots::line(&repo, &["show", "-s", "--format=%H %P %T", merge])?;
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
    match compare(&repo, &pair, false) {
        Ok(evidence) => Ok(evidence),
        Err(error) => super::unavailable_locked(&git, &pair, &error.to_string()),
    }
}

pub(in crate::workspace::landing) fn prepare(git: &Path, number: u64, pair: &Pair) -> Result<()> {
    let repo = git.parent().ok_or("Missing primary checkout")?;
    super::super::serial::fetch_ref(repo, &format!("refs/pull/{number}/merge"))?;
    let ids = slots::line(repo, &["show", "-s", "--format=%H %P %T", "FETCH_HEAD"])?;
    if ids != [pair.merge, pair.base, pair.head, pair.tree].join(" ") {
        return Err("Fetched merge, parents or tree differ from Verify".into());
    }
    let _lock = super::lock(git, pair)?;
    if let Err(error) = compare(repo, pair, true) {
        super::unavailable_locked(git, pair, &error.to_string())?;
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

fn compare(repo: &Path, pair: &Pair, automatic: bool) -> Result<Value> {
    let parent = repo.join(".git/ac-screens");
    fs::create_dir_all(&parent)?;
    let dir = parent.join(pair.merge);
    let out = admit(&parent, pair.merge)?;
    let out_path = out.path().canonicalize()?;
    let tmp = tempfile::tempdir_in(out.path())?;
    let root = tmp.path().canonicalize()?;
    let store = root.join("seed");

    let repository = root.join("repository");
    fs::create_dir(&repository)?;
    fs::write(repository.join("README.md"), "First use\n")?;
    let repositories = root.join("repositories.json");
    fs::write(&repositories, json!({"ac":repository}).to_string())?;
    let source = root.join("source");
    let origin = repo.to_str().ok_or("The checkout path must be UTF-8")?;
    slots::line(&root, &["clone", "-q", "-n", "--shared", origin, "source"])?;
    for (side, revision) in [("before", pair.base), ("after", pair.merge)] {
        slots::line(&source, &["checkout", "-q", "-f", "--detach", revision])?;
        build(&source, &root.join(side), automatic)?;
    }
    seed(&store)?;
    for side in ["before", "after"] {
        let checkout = root.join(side);
        let scratch = tempfile::tempdir_in(&root)?;
        look::serve_and_capture(
            &store,
            &checkout.join("ac"),
            &checkout.join("workspace"),
            &out_path.join(side),
            scratch.path(),
            Some(look::Fixture {
                repositories: &repositories,
                checkout: repo,
                automatic,
            }),
        )?;
    }
    tmp.close()?;
    let evidence = super::record(&out_path, pair)?;
    fs::rename(out.path(), &dir)?;
    Ok(json!({"directory": dir.strip_prefix(repo)?, "screens":evidence}))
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
