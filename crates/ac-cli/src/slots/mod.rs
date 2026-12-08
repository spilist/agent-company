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
HEAD), `scratch`, an empty folder for stores and other temporary files, `token`, and `deadline`,
the Unix time at which the claim lapses. Stop writing into the slot by then, or renew first.
The worktree shares the repository's objects, so nothing is copied. Files that Git ignores, such
as build output and installed packages, stay in the slot from one claim to the next; everything
else is reset, and submodules are not set up. A branch created in the slot belongs to REPOSITORY
and outlives the claim.

A claim lasts two hours unless --hours says otherwise, up to twenty-four. renew makes it last
that long from now and never shortens it. When no slot is free, claim fails and names each
holder; it never takes a running claim. list shows every slot, its holder and its token.

A claim past its deadline can be taken. Its uncommitted changes are first saved as
SLOT/leftover.patch (apply it with `git apply`), and commits that no branch reaches are kept under
the reference refs/ac-slot/SLOT in their repository; each is replaced the next time that slot
lapses with work in it. release refuses to drop uncommitted changes or commits that no branch
reaches unless --discard is given; --discard also releases a slot whose worktree is damaged.
A token stops working once its slot is claimed again. release leaves the worktree detached, so a
branch that was checked out in the slot can be deleted or checked out elsewhere.

Slots live in AC_SLOTS, by default ~/.cache/agent-company/slots; AC_SLOT_COUNT sets how many,
three by default. A released slot larger than AC_SLOT_MEGABYTES, 3072 by default, drops the
files that Git ignores, so each slot keeps at most about one build. `ac slot rules` prints the claim rules.";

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

fn megabytes_limit() -> Result<u64> {
    match std::env::var("AC_SLOT_MEGABYTES") {
        Ok(text) => Ok(text
            .parse()
            .map_err(|_| "AC_SLOT_MEGABYTES must be a number")?),
        Err(_) => Ok(generated::DEFAULT_MEGABYTES),
    }
}

/// Bytes of the regular files under `path`, not following links.
fn size(path: &Path) -> u64 {
    let Ok(kind) = fs::symlink_metadata(path) else {
        return 0;
    };
    if kind.is_file() {
        return kind.len();
    }
    if !kind.is_dir() {
        return 0;
    }
    fs::read_dir(path)
        .map(|entries| entries.flatten().map(|entry| size(&entry.path())).sum())
        .unwrap_or(0)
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

fn save(root: &Path, state: &State) -> Result<()> {
    use std::io::Write;
    let staged = root.join("state.json.new");
    let mut file = fs::File::create(&staged)?;
    file.write_all(&serde_json::to_vec_pretty(state)?)?;
    file.sync_all()?;
    fs::rename(staged, root.join("state.json"))?;
    Ok(())
}

/// Holds the machine's slot lock for one read, one decision and the writes of the slot record.
fn locked<T>(root: &Path, act: impl FnOnce(&mut State) -> Result<T>) -> Result<T> {
    fs::create_dir_all(root)?;
    let lock = fs::File::create(root.join("lock"))?;
    lock.lock()?;
    let record = root.join("state.json");
    let mut state: State = match fs::read(&record) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|error| {
            format!(
                "{} is damaged ({error}). Move it aside to start with every slot free; holders must claim again.",
                record.display()
            )
        })?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => State::default(),
        Err(error) => return Err(error.into()),
    };
    let count = count()?;
    if state.slots.len() < count {
        state.slots.resize_with(count, Slot::default);
    }
    let result = act(&mut state)?;
    save(root, &state)?;
    Ok(result)
}

fn minutes(deadline: u64, now: u64) -> u64 {
    deadline.saturating_sub(now).div_ceil(60)
}

fn uncommitted(tree: &Path) -> Result<String> {
    line(tree, &["status", "--porcelain"])
}

fn unreferenced(tree: &Path) -> Result<bool> {
    Ok(git(tree, &["for-each-ref", "--count=1", "--contains", "HEAD"])?.is_empty())
}

/// Saves what a lapsed claim left only in its slot: uncommitted changes as the slot's one patch,
/// and commits that no reference reaches under the slot's one reference.
fn keep(tree: &Path, directory: &Path, number: usize) -> Result<Value> {
    let reference = format!("refs/ac-slot/{number}");
    let kept = unreferenced(tree)?;
    if kept {
        git(tree, &["update-ref", &reference, "HEAD"])?;
    }
    git(tree, &["add", "--all"])?;
    let patch = git(tree, &["diff", "--cached", "--binary", "HEAD"])?;
    let path = directory.join("leftover.patch");
    if !patch.is_empty() {
        fs::write(&path, &patch)?;
    }
    if !kept && patch.is_empty() {
        return Ok(Value::Null);
    }
    Ok(json!({
        "patch": (!patch.is_empty()).then_some(path),
        "reference": kept.then_some(reference),
    }))
}

/// Unfinished Git operations that a forced checkout leaves behind.
const UNFINISHED: [&str; 6] = [
    "rebase-merge",
    "rebase-apply",
    "MERGE_HEAD",
    "CHERRY_PICK_HEAD",
    "REVERT_HEAD",
    "BISECT_LOG",
];

/// Makes the slot's worktree a clean checkout of `commit` and its scratch folder empty.
fn prepare(
    repository: &Path,
    earlier: Option<&str>,
    reuse: bool,
    directory: &Path,
    commit: &str,
) -> Result<()> {
    let tree = directory.join("tree");
    if reuse {
        let private = PathBuf::from(line(&tree, &["rev-parse", "--absolute-git-dir"])?);
        for name in UNFINISHED {
            let path = private.join(name);
            if path.is_dir() {
                fs::remove_dir_all(path)?;
            } else if path.exists() {
                fs::remove_file(path)?;
            }
        }
        git(&tree, &["checkout", "--force", "--detach", commit])?;
        git(&tree, &["clean", "--force", "--force", "-d"])?;
    } else {
        if tree.exists() {
            fs::remove_dir_all(&tree)?;
        }
        if let Some(earlier) = earlier {
            let _ = git(Path::new(earlier), &["worktree", "prune"]);
        }
        git(repository, &["worktree", "prune"])?;
        let tree = tree.to_str().ok_or("The slot path must be UTF-8")?;
        git(repository, &["worktree", "add", "--detach", tree, commit])?;
    }
    empty(&directory.join("scratch"))
}

fn empty(scratch: &Path) -> Result<()> {
    if scratch.exists() {
        fs::remove_dir_all(scratch)?;
    }
    Ok(fs::create_dir(scratch)?)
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
        let tree = directory.join("tree");
        fs::create_dir_all(&directory)?;
        let observed = tree
            .join(".git")
            .exists()
            .then(|| shared(&tree).ok())
            .flatten();
        let leftover = match (&slot.holder, &observed) {
            (Some(_), Some(_)) => keep(&tree, &directory, number)?,
            _ => Value::Null,
        };
        let earlier = slot.repository.replace(shared_directory.clone());
        let deadline = now + hours * 3600;
        slot.generation += 1;
        slot.holder = Some(Holder {
            owner: owner.into(),
            deadline,
        });
        let token = format!("{number}.{}", slot.generation);
        save(&root, state)?;
        let reuse = observed.as_deref() == Some(&shared_directory);
        if let Err(error) = prepare(repository, earlier.as_deref(), reuse, &directory, &commit) {
            state.slots[index].holder = None;
            return match save(&root, state) {
                Ok(()) => Err(format!("Slot {number} could not be prepared and is free again: {error}").into()),
                Err(unsaved) => Err(format!("Slot {number} could not be prepared ({error}) and stays claimed until {deadline} ({unsaved})").into()),
            };
        }
        Ok(json!({
            "slot": number,
            "token": token,
            "tree": tree,
            "scratch": directory.join("scratch"),
            "commit": commit,
            "deadline": deadline,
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
        let Some(stays) = generated::step(slot.holder.is_some(), lapsed, current, action) else {
            return Err(
                format!("Slot {number} is no longer this token's claim; nothing changed.").into(),
            );
        };
        let result = act(slot, &root.join(number.to_string()), now)?;
        if !stays {
            slot.holder = None;
        }
        Ok(result)
    })
}

fn release(token: &str, discard: bool) -> Result<Value> {
    held(token, Action::Release, |_, directory, _| {
        let tree = directory.join("tree");
        if !discard {
            let (changes, loose) = uncommitted(&tree)
                .and_then(|changes| Ok((changes, unreferenced(&tree)?)))
                .map_err(|error| {
                    format!("{error}\nPass --discard to release the slot as it is.")
                })?;
            if !generated::releasable(!changes.is_empty(), loose, discard) {
                let shown: Vec<_> = changes.lines().take(10).collect();
                return Err(format!(
                    "{} holds work that exists nowhere else{}{}\nCommit it to a branch, or pass --discard.",
                    tree.display(),
                    if loose { ": its commits are on no branch" } else { "" },
                    if shown.is_empty() { String::new() } else { format!(":\n{}", shown.join("\n")) },
                )
                .into());
            }
        }
        let _ = git(&tree, &["checkout", "--detach"]);
        empty(&directory.join("scratch"))?;
        let megabytes = size(directory) / (1024 * 1024);
        let trimmed = generated::overgrown(megabytes, megabytes_limit()?);
        if trimmed {
            let _ = git(&tree, &["clean", "--force", "--force", "-d", "-X"]);
        }
        Ok(json!({"released": true, "megabytes": megabytes, "caches_dropped": trimmed}))
    })
}

fn renew(token: &str, hours: u64) -> Result<Value> {
    held(token, Action::Renew, |slot, _, now| {
        let holder = slot.holder.as_mut().ok_or("The slot has no holder")?;
        holder.deadline = generated::renewed(holder.deadline, now, hours * 3600);
        Ok(json!({"deadline": holder.deadline, "minutes_left": minutes(holder.deadline, now)}))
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
                    "token": holder.map(|_| format!("{number}.{}", slot.generation)),
                    "deadline": holder.map(|holder| holder.deadline),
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
        ["--help" | "-h"] | [_, "--help" | "-h"] => {
            println!("{HELP}");
            return Ok(());
        }
        _ => return Err(HELP.into()),
    };
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}

#[cfg(test)]
mod model_tests;
