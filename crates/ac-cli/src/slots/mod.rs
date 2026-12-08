//! A fixed number of work slots per machine, reused by one claim after another.
use generated::Action;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

pub mod generated;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const HELP: &str = "usage: ac slot claim REPOSITORY OWNER [--ref REVISION] [--hours N]
       ac slot renew TOKEN [--hours N]
       ac slot release TOKEN [--discard]
       ac slot list
       ac slot rules

A machine keeps a fixed number of work slots instead of a new copy for each piece of work.
claim returns one as JSON: `tree`, a Git worktree of REPOSITORY detached at REVISION (default
HEAD), `scratch`, an empty folder for stores and other temporary files, and `token`.
The worktree shares the repository's objects, so nothing is copied. Files that Git ignores, such
as build output and installed packages, stay in the slot from one claim to the next; everything
else is reset. A branch created in the slot belongs to REPOSITORY and outlives the claim.

A claim lasts two hours unless --hours says otherwise, up to twenty-four; renew extends it.
When no slot is free, claim fails and names each holder; it never takes a running claim.
A claim past its deadline can be taken: its uncommitted changes are first saved as
SLOT/leftover.patch, one per slot. release refuses to drop uncommitted changes or commits that
no branch reaches unless --discard is given. A token stops working once its slot is claimed again.

Slots live in AC_SLOTS, by default ~/.cache/agent-company/slots; AC_SLOT_COUNT sets how many,
three by default. `ac slot rules` prints the claim rules.";

#[derive(Serialize, Deserialize, Clone)]
struct Holder {
    owner: String,
    deadline: u64,
}

#[derive(Serialize, Deserialize, Default)]
struct Slot {
    generation: u64,
    holder: Option<Holder>,
    /// The Git directory shared by the repository that the worktree belongs to.
    repository: Option<String>,
}

#[derive(Serialize, Deserialize, Default)]
struct State {
    slots: Vec<Slot>,
}

fn now() -> Result<u64> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())
}

fn root() -> Result<PathBuf> {
    match std::env::var_os("AC_SLOTS") {
        Some(path) => Ok(path.into()),
        None => Ok(
            PathBuf::from(std::env::var_os("HOME").ok_or("Set AC_SLOTS or HOME")?)
                .join(".cache/agent-company/slots"),
        ),
    }
}

fn count() -> Result<usize> {
    let count = match std::env::var("AC_SLOT_COUNT") {
        Ok(text) => text.parse().map_err(|_| "AC_SLOT_COUNT must be a number")?,
        Err(_) => generated::DEFAULT_SLOTS,
    };
    if !generated::valid_count(count) {
        return Err(format!("AC_SLOT_COUNT must be 1 to {}", generated::MAXIMUM_SLOTS).into());
    }
    Ok(usize::try_from(count)?)
}

/// Runs Git in `directory` and returns its output, or its complaint.
fn git(directory: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let output = Command::new("git")
        .arg("-C")
        .arg(directory)
        .args(args)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .output()?;
    if !output.status.success() {
        return Err(format!(
            "git {} in {}: {}",
            args.join(" "),
            directory.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }
    Ok(output.stdout)
}

fn line(directory: &Path, args: &[&str]) -> Result<String> {
    Ok(String::from_utf8(git(directory, args)?)?.trim().to_owned())
}

/// The Git directory shared by every worktree of the repository that `directory` is in.
fn shared(directory: &Path) -> Result<String> {
    line(
        directory,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )
}

/// Holds the machine's slot lock for one read, one decision and one write of the slot record.
fn locked<T>(root: &Path, act: impl FnOnce(&mut State) -> Result<T>) -> Result<T> {
    fs::create_dir_all(root)?;
    let lock = fs::File::create(root.join("lock"))?;
    lock.lock()?;
    let record = root.join("state.json");
    let mut state: State = match fs::read(&record) {
        Ok(bytes) => serde_json::from_slice(&bytes)?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => State::default(),
        Err(error) => return Err(error.into()),
    };
    let count = count()?;
    if state.slots.len() < count {
        state.slots.resize_with(count, Slot::default);
    }
    let result = act(&mut state)?;
    let staged = root.join("state.json.new");
    fs::write(&staged, serde_json::to_vec_pretty(&state)?)?;
    fs::rename(staged, record)?;
    Ok(result)
}

fn minutes(deadline: u64, now: u64) -> u64 {
    deadline.saturating_sub(now).div_ceil(60)
}

fn uncommitted(tree: &Path) -> Result<String> {
    line(tree, &["status", "--porcelain"])
}

/// Saves a slot's uncommitted changes as its one leftover patch.
fn keep(tree: &Path, directory: &Path) -> Result<Option<PathBuf>> {
    git(tree, &["add", "--all"])?;
    let patch = git(tree, &["diff", "--cached", "--binary", "HEAD"])?;
    if patch.is_empty() {
        return Ok(None);
    }
    let path = directory.join("leftover.patch");
    fs::write(&path, patch)?;
    Ok(Some(path))
}

/// Makes the slot's worktree a clean checkout of `commit` and its scratch folder empty.
fn prepare(
    repository: &Path,
    shared_directory: &str,
    slot: &Slot,
    directory: &Path,
    commit: &str,
) -> Result<Option<PathBuf>> {
    let tree = directory.join("tree");
    fs::create_dir_all(directory)?;
    let present = tree.join(".git").exists();
    let leftover = if present && slot.holder.is_some() {
        keep(&tree, directory)?
    } else {
        None
    };
    if present && shared(&tree).ok().as_deref() == Some(shared_directory) {
        git(&tree, &["checkout", "--force", "--detach", commit])?;
        git(&tree, &["clean", "--force", "-d"])?;
    } else {
        if tree.exists() {
            fs::remove_dir_all(&tree)?;
        }
        if let Some(earlier) = &slot.repository {
            // The earlier repository forgets the worktree that was just removed; it may be gone itself.
            let _ = git(Path::new(earlier), &["worktree", "prune"]);
        }
        git(repository, &["worktree", "prune"])?;
        let tree = tree.to_str().ok_or("The slot path must be UTF-8")?;
        git(repository, &["worktree", "add", "--detach", tree, commit])?;
    }
    let scratch = directory.join("scratch");
    if scratch.exists() {
        fs::remove_dir_all(&scratch)?;
    }
    fs::create_dir(&scratch)?;
    Ok(leftover)
}

fn claim(repository: &Path, owner: &str, revision: &str, hours: u64) -> Result<Value> {
    if owner.is_empty() || owner.chars().count() > 80 || owner.chars().any(char::is_control) {
        return Err("OWNER is one line of at most 80 characters".into());
    }
    let shared_directory = shared(repository)?;
    let commit = line(
        repository,
        &["rev-parse", "--verify", &format!("{revision}^{{commit}}")],
    )?;
    let root = root()?;
    let count = count()?;
    locked(&root, |state| {
        let now = now()?;
        let slots = &mut state.slots[..count];
        let flags: Vec<_> = slots
            .iter()
            .map(|slot| {
                let same = slot.repository.as_deref() == Some(&shared_directory);
                match &slot.holder {
                    Some(holder) => (true, generated::lapsed(holder.deadline, now), same),
                    None => (false, false, same),
                }
            })
            .collect();
        let Some(index) = generated::choose(&flags) else {
            let holders: Vec<_> = slots
                .iter()
                .zip(1..)
                .filter_map(|(slot, number)| {
                    let holder = slot.holder.as_ref()?;
                    Some(format!(
                        "slot {number} is held by {} for {} more minutes",
                        holder.owner,
                        minutes(holder.deadline, now)
                    ))
                })
                .collect();
            return Err(format!(
                "No work slot is free: {}. Wait, or ask a holder to release.",
                holders.join("; ")
            )
            .into());
        };
        let slot = &mut slots[index];
        let number = index + 1;
        let directory = root.join(number.to_string());
        let leftover = prepare(repository, &shared_directory, slot, &directory, &commit)?;
        slot.generation += 1;
        slot.repository = Some(shared_directory.clone());
        slot.holder = Some(Holder {
            owner: owner.into(),
            deadline: now + hours * 3600,
        });
        Ok(json!({
            "slot": number,
            "token": format!("{number}.{}", slot.generation),
            "tree": directory.join("tree"),
            "scratch": directory.join("scratch"),
            "commit": commit,
            "minutes_left": hours * 60,
            "leftover": leftover,
        }))
    })
}

/// Applies a holder's action to the slot its token names, if the token is still the slot's claim.
fn held(
    token: &str,
    action: Action,
    act: impl FnOnce(&mut Slot, &Path, u64) -> Result<Value>,
) -> Result<Value> {
    let (number, generation) = token
        .split_once('.')
        .and_then(|(number, generation)| {
            Some((
                number.parse::<usize>().ok()?,
                generation.parse::<u64>().ok()?,
            ))
        })
        .filter(|(number, _)| *number > 0)
        .ok_or("TOKEN is the token that claim returned")?;
    let root = root()?;
    locked(&root, |state| {
        let now = now()?;
        let slot = state
            .slots
            .get_mut(number - 1)
            .ok_or("TOKEN names no slot")?;
        let lapsed = slot
            .holder
            .as_ref()
            .is_some_and(|holder| generated::lapsed(holder.deadline, now));
        let current = slot.generation == generation;
        if generated::step(slot.holder.is_some(), lapsed, current, action).is_none() {
            return Err(
                format!("Slot {number} is no longer this token's claim; nothing changed.").into(),
            );
        }
        act(slot, &root.join(number.to_string()), now)
    })
}

fn release(token: &str, discard: bool) -> Result<Value> {
    held(token, Action::Release, |slot, directory, _| {
        let tree = directory.join("tree");
        let changes = uncommitted(&tree)?;
        let unreferenced =
            git(&tree, &["for-each-ref", "--count=1", "--contains", "HEAD"])?.is_empty();
        if !generated::releasable(!changes.is_empty(), unreferenced, discard) {
            let shown: Vec<_> = changes.lines().take(10).collect();
            return Err(format!(
                "{} holds work that exists nowhere else{}{}\nCommit it to a branch, or pass --discard.",
                tree.display(),
                if unreferenced { ": its commits are on no branch" } else { "" },
                if shown.is_empty() { String::new() } else { format!(":\n{}", shown.join("\n")) },
            )
            .into());
        }
        slot.holder = None;
        Ok(json!({"released": true}))
    })
}

fn renew(token: &str, hours: u64) -> Result<Value> {
    held(token, Action::Renew, |slot, _, now| {
        let holder = slot.holder.as_mut().ok_or("The slot has no holder")?;
        holder.deadline = now + hours * 3600;
        Ok(json!({"minutes_left": hours * 60}))
    })
}

fn list() -> Result<Value> {
    let root = root()?;
    locked(&root, |state| {
        let now = now()?;
        let slots: Vec<_> = state
            .slots
            .iter()
            .zip(1..)
            .map(|(slot, number): (_, usize)| {
                let holder = slot.holder.as_ref();
                json!({
                    "slot": number,
                    "owner": holder.map(|holder| &holder.owner),
                    "minutes_left": holder.map(|holder| minutes(holder.deadline, now)),
                    "lapsed": holder.map(|holder| generated::lapsed(holder.deadline, now)),
                    "repository": slot.repository,
                    "tree": root.join(number.to_string()).join("tree"),
                })
            })
            .collect();
        Ok(json!({"slots": slots}))
    })
}

/// Reads `--hours N`, `--ref REVISION` and `--discard` after the positional arguments.
fn options<'a>(args: &[&'a str], allowed: &[&str]) -> Result<(u64, &'a str, bool)> {
    let (mut hours, mut revision, mut discard) = (generated::DEFAULT_HOURS, "HEAD", false);
    let mut args = args.iter();
    while let Some(option) = args.next() {
        if !allowed.contains(option) {
            return Err(HELP.into());
        }
        match (*option, args.next()) {
            ("--discard", None) => discard = true,
            ("--ref", Some(value)) => revision = value,
            ("--hours", Some(value)) => {
                hours = value
                    .parse()
                    .ok()
                    .filter(|hours| generated::valid_hours(*hours))
                    .ok_or_else(|| format!("--hours is 1 to {}", generated::MAXIMUM_HOURS))?;
            }
            _ => return Err(HELP.into()),
        }
    }
    Ok((hours, revision, discard))
}

pub fn run(args: &[String]) -> Result<()> {
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["rules"] => {
            print!("{}", generated::RULES);
            return Ok(());
        }
        ["claim", repository, owner, tail @ ..] if !repository.starts_with('-') => {
            let (hours, revision, _) = options(tail, &["--ref", "--hours"])?;
            claim(Path::new(repository), owner, revision, hours)?
        }
        ["renew", token, tail @ ..] => renew(token, options(tail, &["--hours"])?.0)?,
        ["release", token, tail @ ..] => release(token, options(tail, &["--discard"])?.2)?,
        ["list"] => list()?,
        ["--help" | "-h"] => {
            println!("{HELP}");
            return Ok(());
        }
        _ => return Err(HELP.into()),
    };
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}

#[cfg(test)]
mod tests;
