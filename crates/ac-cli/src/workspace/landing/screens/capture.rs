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

fn build(repo: &Path, out: &Path, revision: &str, automatic: bool) -> Result<()> {
    let claim = slots::claim(repo, &format!("screens-{revision}"), revision)?;
    let token = claim["token"].as_str().ok_or("Missing screen slot token")?;
    let built = stage(&claim, out, automatic);
    slots::release(token, true).map_err(|e| format!("Release screen slot {token}: {e}"))?;
    built
}

fn stage(claim: &Value, out: &Path, automatic: bool) -> Result<()> {
    let root = Path::new(claim["tree"].as_str().ok_or("Missing screen checkout")?);
    if root.join("web/node_modules").is_symlink() {
        return Err("Screen build needs private web dependencies".into());
    }
    run(
        root,
        "cargo",
        &[
            "build",
            "--quiet",
            "--locked",
            "--bin",
            "ac",
            "--target-dir",
            "target",
        ],
        automatic,
    )?;
    for args in [&["ci", "--ignore-scripts"][..], &["run", "workspace"]] {
        run(&root.join("web"), "npm", args, automatic)?;
    }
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
    compare(&repo, &pair, false)
}

pub(in crate::workspace::landing) fn prepare(git: &Path, number: u64, pair: &Pair) -> Result<()> {
    let repo = git.parent().ok_or("Missing primary checkout")?;
    super::super::serial::fetch_ref(repo, &format!("refs/pull/{number}/merge"))?;
    let ids = slots::line(repo, &["show", "-s", "--format=%H %P %T", "FETCH_HEAD"])?;
    if ids != [pair.merge, pair.base, pair.head, pair.tree].join(" ") {
        return Err("Fetched merge, parents or tree differ from Verify".into());
    }
    compare(repo, pair, true)?;
    Ok(())
}

fn compare(repo: &Path, pair: &Pair, automatic: bool) -> Result<Value> {
    let parent = repo.join(".git/ac-screens");
    fs::create_dir_all(&parent)?;
    if !super::generated::capture_room(fs::read_dir(&parent)?.count() as u64) {
        return Err("Review and remove completed comparisons under .git/ac-screens first".into());
    }
    let dir = parent.join(pair.merge);
    if dir.exists() {
        return Err(format!("Inspect existing evidence at {}", dir.display()).into());
    }
    let out = tempfile::tempdir_in(parent)?;
    let out_path = out.path().canonicalize()?;
    let tmp = tempfile::tempdir_in(out.path())?;
    let root = tmp.path().canonicalize()?;
    let store = root.join("seed");

    let repository = root.join("repository");
    fs::create_dir(&repository)?;
    fs::write(repository.join("README.md"), "First use\n")?;
    let repositories = root.join("repositories.json");
    fs::write(&repositories, json!({"ac":repository}).to_string())?;
    for (side, revision) in [("before", pair.base), ("after", pair.merge)] {
        let checkout = root.join(side);
        build(repo, &checkout, revision, automatic)?;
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
