use generated::Action;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

pub mod generated;
mod trust;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const HELP: &str = "usage: ac slot claim REPOSITORY OWNER [--ref REVISION]
       ac slot release TOKEN [--discard]
       ac slot list
       ac slot rules
       ac slot trust setup|status|grant CLI|revoke CLI

A machine keeps a fixed number of work slots instead of a new copy for each piece of work.
claim returns one as JSON: `tree`, a Git worktree of REPOSITORY detached at REVISION (default
HEAD), `scratch`, an empty folder for stores and other temporary files, and `token`.
The worktree shares the repository's objects, so nothing is copied. Files that Git ignores, such
as build output and installed packages, stay in the slot from one claim to the next; everything
else is reset, and submodules are not set up. A branch created in the slot belongs to REPOSITORY
and outlives the claim.

A claim lasts until it is released; a held slot is never taken. When no slot is free, claim fails
and names each holder. list shows every slot, its holder and its token, so a claim whose holder
has stopped can be released by anyone. A clean tree is also how work waiting for review looks,
so confirm with the holder or whoever delegated to it before releasing another's claim.

release refuses to drop uncommitted changes or commits that no branch reaches unless --discard is
given; --discard also releases a slot whose worktree is damaged. A token stops working once its
slot is released. release leaves the worktree detached, so a branch that was checked out in the
slot can be deleted or checked out elsewhere.

Slots live in AC_SLOTS, by default ~/.cache/agent-company/slots; AC_SLOT_COUNT sets how many,
three by default. A released slot larger than AC_SLOT_MEGABYTES, 3072 by default, drops the
files that Git ignores, so each slot keeps at most about one build. `ac slot rules` prints the claim rules.";

#[derive(Serialize, Deserialize)]
struct Holder {
    owner: String,
}

#[derive(Serialize, Deserialize, Default)]
struct Slot {
    generation: u64,
    holder: Option<Holder>,
}

#[derive(Serialize, Deserialize, Default)]
struct State {
    slots: Vec<Slot>,
    /// This inventory's identity, stamped on every worker board row. One
    /// random value per slot root; `None` is a legacy file.
    #[serde(default)]
    inventory: Option<String>,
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
        Err(_) => Ok(generated::default_megabytes()),
    }
}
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

pub(crate) fn capacity() -> Result<usize> {
    count()
}
fn count() -> Result<usize> {
    let count = match std::env::var("AC_SLOT_COUNT") {
        Ok(text) => text.parse().map_err(|_| "AC_SLOT_COUNT must be a number")?,
        Err(_) => generated::default_slots(),
    };
    if !generated::valid_count(count) {
        return Err(format!("AC_SLOT_COUNT must be 1 to {}", generated::maximum_slots()).into());
    }
    Ok(usize::try_from(count)?)
}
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

pub(crate) fn line(directory: &Path, args: &[&str]) -> Result<String> {
    Ok(String::from_utf8(git(directory, args)?)?.trim().to_owned())
}
pub(crate) fn shared(directory: &Path) -> Result<String> {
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
fn new_inventory() -> Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| "Cannot make a slot inventory identity")?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn locked<T>(root: &Path, act: impl FnOnce(&mut State) -> Result<T>) -> Result<T> {
    fs::create_dir_all(root)?;
    let lock = fs::File::create(root.join("lock"))?;
    lock.lock()?;
    let record = root.join("state.json");
    let mut state: State = match fs::read(&record) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|error| {
            format!(
                "{} is damaged ({error}). Moving it aside frees every slot, so the next claim resets each tree and earlier tokens work again: do it only after every holder has committed its work, and have holders claim again.",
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
    // One inventory identity per slot root, fixed at the first write.
    if state.inventory.is_none() {
        state.inventory = Some(new_inventory()?);
    }
    let result = act(&mut state);
    save(root, &state)?;
    result
}

pub(crate) fn uncommitted(tree: &Path) -> Result<String> {
    line(tree, &["status", "--porcelain", "--untracked-files=normal"])
}

pub(crate) fn unreferenced(tree: &Path) -> Result<bool> {
    Ok(git(tree, &["for-each-ref", "--count=1", "--contains", "HEAD"])?.is_empty())
}
const UNFINISHED: [&str; 6] = [
    "rebase-merge",
    "rebase-apply",
    "MERGE_HEAD",
    "CHERRY_PICK_HEAD",
    "REVERT_HEAD",
    "BISECT_LOG",
];

fn tracked_worker_commit(repository: &Path, commit: &str) -> Result<bool> {
    let out = git(
        repository,
        &["ls-tree", "-r", "--name-only", commit, "--", ".worker"],
    )?;
    Ok(!out.is_empty())
}

fn tree_has_tracked_worker(tree: &Path) -> Result<bool> {
    let out = git(tree, &["ls-files", "--", ".worker"])?;
    Ok(!String::from_utf8_lossy(&out).trim().is_empty())
}

fn prepare(
    repository: &Path,
    shared_directory: &str,
    directory: &Path,
    commit: &str,
) -> Result<()> {
    if tracked_worker_commit(repository, commit)? {
        return Err(format!(
            "Slot preparation refused: repository tracks .worker at {}; the slot would delete tracked content and return a dirty tree",
            commit
        )
        .into());
    }
    let tree = directory.join("tree");
    if tree.join(".git").exists() && shared(&tree).ok().as_deref() == Some(shared_directory) {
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
        git(repository, &["worktree", "prune"])?;
        let tree = tree.to_str().ok_or("The slot path must be UTF-8")?;
        git(repository, &["worktree", "add", "--detach", tree, commit])?;
    }
    // A new holder never inherits the earlier holder's worker record.
    // Only untracked worker metadata is deleted; a tracked .worker was refused above,
    // so deleting it here never makes a clean checkout dirty.
    let _ = fs::remove_dir_all(tree.join(".worker"));
    empty(&directory.join("scratch"))
}

fn empty(scratch: &Path) -> Result<()> {
    if scratch.exists() {
        fs::remove_dir_all(scratch)?;
    }
    Ok(fs::create_dir(scratch)?)
}

pub(crate) fn claim(repository: &Path, owner: &str, revision: &str) -> Result<Value> {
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
        let slots = &mut state.slots[..count];
        let held: Vec<_> = slots.iter().map(|slot| slot.holder.is_some()).collect();
        let Some(index) = generated::choose(&held).map(|index| index as usize) else {
            let holders: Vec<_> = slots
                .iter()
                .zip(1..)
                .filter_map(|(slot, number)| {
                    Some(format!(
                        "slot {number} is held by {}",
                        slot.holder.as_ref()?.owner
                    ))
                })
                .collect();
            return Err(format!(
                "No work slot is free: {}. Ask a holder to release; `ac slot list` shows each token, and a clean tree does not show that its holder has stopped, so confirm with the holder or its delegator before releasing another's claim.",
                holders.join("; ")
            )
            .into());
        };
        let number = index + 1;
        let directory = root.join(number.to_string());
        fs::create_dir_all(&directory)?;
        prepare(repository, &shared_directory, &directory, &commit).map_err(|error| {
            format!("Slot {number} could not be prepared and stays free: {error}")
        })?;
        let slot = &mut slots[index];
        slot.generation += 1;
        slot.holder = Some(Holder {
            owner: owner.into(),
        });
        Ok(json!({
            "slot": number,
            "token": format!("{number}.{}", slot.generation),
            "tree": directory.join("tree"),
            "scratch": directory.join("scratch"),
            "commit": commit,
        }))
    })
}

pub(crate) fn release(token: &str, discard: bool) -> Result<Value> {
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
        let slot = state
            .slots
            .get_mut(number - 1)
            .ok_or("TOKEN names no slot")?;
        let current = slot.generation == generation;
        if generated::step(slot.holder.is_some(), current, Action::Release).is_none() {
            return Err(
                format!("Slot {number} is no longer this token's claim; nothing changed.").into(),
            );
        }
        let directory = root.join(number.to_string());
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
        let megabytes = size(&directory) / (1024 * 1024);
        let trimmed = generated::overgrown(megabytes, megabytes_limit()?);
        if trimmed {
            let _ = git(&tree, &["clean", "--force", "--force", "-d", "-X"]);
        }
        // The released tree never keeps the earlier holder's worker record, under the same
        // lock that frees the slot, so the next holder never shares it. A tracked .worker is
        // never deleted, so a clean checkout is not made dirty; that content was refused at
        // claim, and what remains is only generated metadata. A git error is treated as
        // tracked (fail closed) so a damaged tree is not wiped.
        let tracked = tree.exists() && tree_has_tracked_worker(&tree).unwrap_or(true);
        if !tracked {
            let _ = fs::remove_dir_all(tree.join(".worker"));
        }
        slot.holder = None;
        Ok(json!({"released": true, "megabytes": megabytes, "caches_dropped": trimmed}))
    })
}

fn read_state() -> Result<State> {
    let root = root()?;
    let bytes = match fs::read(root.join("state.json")) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(format!(
                "Slot inventory {} is unavailable (state.json missing); refusing to treat it as empty",
                root.join("state.json").display()
            )
            .into());
        }
        Err(error) => return Err(error.into()),
    };
    Ok(serde_json::from_slice(&bytes)?)
}

pub(crate) fn held_owners() -> Result<Vec<String>> {
    let state = read_state()?;
    Ok(state
        .slots
        .iter()
        .filter_map(|slot| slot.holder.as_ref().map(|holder| holder.owner.clone()))
        .collect())
}

/// The inventory identity stamped on rows emitted from this root.
pub(crate) fn inventory() -> Result<Option<String>> {
    Ok(read_state()?.inventory)
}

/// One slot as a sweep sees it: number, generation and holder.
pub(crate) struct SlotSnapshot {
    pub number: usize,
    pub generation: u64,
    pub holder: Option<String>,
}

/// One read of the inventory: identity plus slots, for the sweep.
pub(crate) fn owners() -> Result<(Option<String>, Vec<SlotSnapshot>)> {
    let state = read_state()?;
    let map = |(index, slot): (usize, &Slot)| SlotSnapshot {
        number: index + 1,
        generation: slot.generation,
        holder: slot.holder.as_ref().map(|h| h.owner.clone()),
    };
    let slots = state.slots.iter().enumerate().map(map).collect();
    Ok((state.inventory, slots))
}

pub(crate) fn list() -> Result<Value> {
    let root = root()?;
    fs::create_dir_all(&root)?;
    let lock = fs::File::create(root.join("lock"))?;
    lock.lock()?;
    let record = root.join("state.json");
    let count = count()?;
    let state: State = match fs::read(&record) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|error| {
            format!(
                "{} is damaged ({error}). Moving it aside frees every slot, so the next claim resets each tree and earlier tokens work again: do it only after every holder has committed its work, and have holders claim again.",
                record.display()
            )
        })?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => State::default(),
        Err(error) => return Err(error.into()),
    };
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
                "tree": root.join(number.to_string()).join("tree"),
            })
        })
        .collect();
    let mut slots = slots;
    while slots.len() < count {
        let number = slots.len() + 1;
        slots.push(json!({
            "slot": number,
            "owner": null,
            "token": null,
            "tree": root.join(number.to_string()).join("tree"),
        }));
    }
    Ok(json!({"slots": slots}))
}

pub fn run(args: &[String]) -> Result<()> {
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    if args.first() == Some(&"trust") {
        return trust::run(&args[1..]);
    }
    let result = match args.as_slice() {
        ["rules"] => {
            print!("{}", generated::RULES);
            return Ok(());
        }
        ["claim", repository, owner] if !repository.starts_with('-') => {
            claim(Path::new(repository), owner, "HEAD")?
        }
        ["claim", repository, owner, "--ref", revision] if !repository.starts_with('-') => {
            claim(Path::new(repository), owner, revision)?
        }
        ["release", token] => release(token, false)?,
        ["release", token, "--discard"] => release(token, true)?,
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

#[test]
fn every_translated_rule_matches_its_lean_definition_on_every_sample() {
    crate::test_lean::compare("slots", &[("slots", generated::rule)]);
}
