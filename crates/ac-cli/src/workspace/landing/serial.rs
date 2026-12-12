use super::{
    Result, Work,
    generated::{self, Action},
    github::GitHub,
    github_publish, installer,
    manual::{self, Integration, PENDING, REPO},
    oid,
};
use crate::{slots::line, storage, workspace::store};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

pub(super) fn ac_repo() -> bool {
    env::var("AC_LANDING_GITHUB_REPO").is_ok_and(|s| s.eq_ignore_ascii_case(REPO))
}

pub(in crate::workspace) fn enabled() -> bool {
    ac_repo()
        && env::var("AC_LANDING_PROVIDER").as_deref() == Ok("builtin:github")
        && env::var("AC_LANDING_GITHUB_SLUG").as_deref() == Ok("ac")
        && env::var("AC_LANDING_MANAGED_INSTALL").as_deref() == Ok("1")
}

fn mode(report: &Value) -> Option<String> {
    let mut rows = report["evidence"]
        .as_array()?
        .iter()
        .filter(|r| r["reference"] == "ac:queue");
    let mode = rows.next()?["observation"].as_str()?;
    rows.next().is_none().then(|| mode.to_owned())
}

pub(super) fn eligible(db: &Connection, report: &Value) -> Result<bool> {
    let mode = mode(report);
    if mode.is_none() {
        return Ok(false);
    }
    let passed = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_report_gates WHERE report=?1 AND status='pass')",
        [report["id"].as_str().ok_or("Missing report")?],
        |r| r.get(0),
    )?;
    Ok(generated::serial_entry(passed, mode.is_some(), &mode))
}

pub(super) fn select(db: &Connection, candidates: &mut Vec<(String, Work)>) -> Result<()> {
    let mut query = db.prepare("SELECT report FROM landing_progress WHERE status='active'")?;
    let active = query
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let turn = candidates
        .iter()
        .enumerate()
        .position(|(index, (_, work))| {
            generated::serial_turn(
                active.contains(&work.report),
                index == 0,
                active.len() as u64,
            )
        });
    if let Some(index) = turn {
        let next = candidates.remove(index);
        candidates.clear();
        candidates.push(next);
    } else if !active.is_empty() {
        return Err(
            "Reconcile outstanding landing reservations before starting the ac queue".into(),
        );
    }
    Ok(())
}

fn checkout() -> Result<PathBuf> {
    let repo = PathBuf::from(env::var("AC_LANDING_GITHUB_CHECKOUT")?).canonicalize()?;
    if !repo.join(".git").is_dir() {
        return Err("The automatic queue requires the primary checkout".into());
    }
    Ok(repo)
}

fn read(path: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

fn fetch(repo: &Path) -> Result<String> {
    let mut command = Command::new("git");
    command
        .current_dir(repo)
        .env("GIT_TERMINAL_PROMPT", "0")
        .args([
            "fetch",
            "--no-tags",
            "origin",
            "refs/heads/main:refs/remotes/origin/main",
        ]);
    super::bounded_for(command, &[], std::time::Duration::from_secs(60))?;
    line(repo, &["rev-parse", "--verify", "refs/remotes/origin/main"])
}

fn integrate(repo: &Path, base: &str, commit: &str) -> Result<Option<(String, String)>> {
    if !oid(base) || !oid(commit) || line(repo, &["cat-file", "-t", commit])? != "commit" {
        return Err("Invalid queue input".into());
    }
    let output = Command::new("git")
        .current_dir(repo)
        .args(["merge-tree", "--write-tree", base, commit])
        .output()?;
    if output.status.code() == Some(1) {
        return Ok(None);
    }
    let tree = String::from_utf8(output.stdout)?.trim().to_owned();
    if !output.status.success() || !oid(&tree) {
        return Err("Unable to compute integration tree".into());
    }
    let date = line(repo, &["show", "-s", "--format=%cI", commit])?;
    let mut command = Command::new("git");
    command.current_dir(repo);
    for role in ["AUTHOR", "COMMITTER"] {
        command
            .env(format!("GIT_{role}_NAME"), "Workspace worker")
            .env(
                format!("GIT_{role}_EMAIL"),
                concat!("worker@", "users.noreply.github.com"),
            )
            .env(format!("GIT_{role}_DATE"), &date);
    }
    command.args([
        "commit-tree",
        &tree,
        "-p",
        base,
        "-p",
        commit,
        "-m",
        "Integrate queued change",
    ]);
    let head = String::from_utf8(super::bounded(command, &[])?)?
        .trim()
        .to_owned();
    if !oid(&head)
        || line(repo, &["show", "-s", "--format=%P %T", &head])?
            != format!("{base} {commit} {tree}")
    {
        return Err("Unexpected integration identity".into());
    }
    Ok(Some((head, tree)))
}

fn clean(repo: &Path) -> Result<()> {
    if line(repo, &["branch", "--show-current"])? != "main"
        || !line(repo, &["status", "--porcelain"])?.is_empty()
    {
        return Err("Queue needs clean primary main".into());
    }
    Ok(())
}

fn publish(root: &Path, repo: &Path, gh: &GitHub, actor: &str, work: &Work) -> Result<Value> {
    let pending = repo.join(PENDING);
    if root.join("landing-install.json").try_exists()?
        || pending.with_extension("red").try_exists()?
    {
        return Err("Resolve existing installation or red main before publication".into());
    }
    clean(repo)?;
    let base = fetch(repo)?;
    let Some((head, tree)) = integrate(repo, &base, &work.commit)? else {
        return Ok(
            json!({"action":generated::serial_action(false,false,false,true,false),"conflict":true}),
        );
    };
    let identity = storage::digest(format!("{}:{base}", work.report).as_bytes());
    let Some(pr) = github_publish::publish(
        REPO,
        &identity,
        &head,
        repo,
        gh.executable,
        Path::new("git"),
        root,
    )?
    else {
        return Ok(json!({"action":"wait"}));
    };
    let number = pr["number"].as_u64().ok_or("Missing integration PR")?;
    let state = || Ok(serde_json::to_value(store::show(root, None, Some(actor))?)?);
    let view = state()?;
    let current = manual::report(&view, &work.task)?;
    let requested = mode(current).as_deref() == Some("decision");
    let candidate = Integration {
        work,
        head: &head,
        base: &base,
        tree: &tree,
    };
    let label = format!("PR #{number} integration {head} on {base}");
    let mut initial = Some(view);
    let result = manual::submit(
        gh,
        &pending,
        &work.task,
        number,
        requested,
        Some(&candidate),
        || initial.take().map_or_else(state, Ok),
    );
    match result {
        Err(error) if !pending.try_exists()? && error.is::<manual::Blocker>() => Ok(
            json!({"action":generated::serial_action(false,false,false,false,true),
                "review":"blocker","review_detail":format!("{label}. {error}")}),
        ),
        Err(error) => {
            eprintln!("Queue {label} held. {error}");
            Ok(json!({"action":"wait","queue":pending.try_exists()?,"review_detail":label}))
        }
        Ok(merged) => Ok(json!({"action":"wait","queue":true,"review":"pass",
            "review_detail":format!("{label}. Merged {}. Waiting for Verify push.", merged["merged"])})),
    }
}

fn resume(root: &Path, repo: &Path, gh: &GitHub, work: &Work) -> Result<Value> {
    let pending = repo.join(PENDING);
    let hold = read(&pending)?;
    if hold["task"] != work.task || hold["report"] != work.report || hold["reported"] != work.commit
    {
        return Err("Another landing owns the hold".into());
    }
    let checked = manual::check_merged(gh, &pending)?;
    let sha = checked["merged"].as_str().ok_or("No confirmed merge")?;
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    let fenced: String = db.query_row(
        "SELECT merged_commit FROM landing_install_fence WHERE task=?1 AND report=?2",
        params![work.task, work.report],
        |r| r.get(0),
    )?;
    if fenced == work.commit {
        return Ok(json!({"action":"fence_install","merged_commit":sha}));
    }
    if fenced != sha || fetch(repo)? != sha {
        return Err("Queue needs the reserved merge at the tip of main".into());
    }
    let reservation = root.join("landing-install.json");
    let installed = if reservation.try_exists()? {
        let record = read(&reservation)?;
        if record["report"] != work.report
            || record["commit"] != sha
            || record["checkout"].as_str().map(Path::new) != Some(repo)
        {
            return Err("Another installation owns the reservation".into());
        }
        let ctl = env::var_os("AC_LANDING_SYSTEMCTL").unwrap_or_else(|| "systemctl".into());
        let status = installer::status(root, Path::new(&ctl))?;
        if status["status"] != "installed" {
            return Err(format!("Waiting for installer {status}").into());
        }
        true
    } else {
        false
    };
    let action = generated::serial_action(true, true, installed, false, false);
    if action == Action::Install {
        clean(repo)?;
        line(repo, &["merge", "--ff-only", sha])?;
        if line(repo, &["rev-parse", "HEAD"])? != sha {
            return Err("Primary main differs from verified merge".into());
        }
        let runner = env::var_os("AC_LANDING_SYSTEMD_RUN").unwrap_or_else(|| "systemd-run".into());
        installer::launch(
            root,
            &work.report,
            repo,
            sha,
            &env::current_exe()?,
            Path::new(&runner),
        )?;
        return Ok(json!({"action":action,"merged":true}));
    }
    Ok(
        json!({"action":action,"review":"pass","review_commit":hold["head"],"review_receipt":hold["review"].to_string(),
        "review_detail":format!("Installed {sha}. {} {}. Screens {}",hold["review"]["reference"],hold["review"]["observation"],hold["screens"]["outcome"])}),
    )
}

pub(super) fn advance(root: &Path, actor: &str, work: &Work) -> Result<Value> {
    let repo = checkout()?;
    let gh = GitHub {
        repository: REPO,
        executable: Path::new("gh"),
    };
    github_publish::verify_remote(Path::new("git"), &repo, REPO)?;
    let pending = repo.join(PENDING);
    let result = if pending.try_exists()? {
        resume(root, &repo, &gh, work)
    } else {
        publish(root, &repo, &gh, actor, work)
    };
    result.or_else(|error| {
        eprintln!("Queue report {} held. {error}", work.report);
        Ok(json!({"action":"wait","queue":pending.try_exists()?}))
    })
}

pub(super) fn cleanup(root: &Path, work: &Work) -> Result<()> {
    for path in [root.join("landing-install.json"), checkout()?.join(PENDING)] {
        if read(&path)?["report"] != work.report {
            return Err("Unexpected landing hold after completion".into());
        }
        fs::remove_file(&path)?;
        fs::File::open(path.parent().ok_or("Missing hold directory")?)?.sync_all()?;
    }
    Ok(())
}
