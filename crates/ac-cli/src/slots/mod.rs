use generated::Action;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

mod cache;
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
three by default. Release trims ignored files only when the visible size in whole MiB
exceeds AC_SLOT_MEGABYTES (3072 by default). An incomplete first scan warns and gives a
lower bound. If that bound exceeds the limit, release asks Git to clear all ignored files
directly. If a complete scan shows an excess, Git tries the root target/ first. Release
skips the full clean only if that succeeds and a complete second scan fits the limit.
`ac slot rules` prints the claim rules.";

#[derive(Serialize, Deserialize)]
struct Holder {
    owner: String,
}

#[derive(Serialize, Deserialize, Default)]
struct Slot {
    generation: u64,
    holder: Option<Holder>,
    #[serde(default)]
    prepare_failed: bool,
}

#[derive(Serialize, Deserialize, Default)]
struct State {
    slots: Vec<Slot>,
    /// One identity per root stamped on worker rows. Legacy files have none.
    #[serde(default)]
    inventory: Option<String>,
}

pub(crate) fn root() -> Result<PathBuf> {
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
        Err(_) => generated::default_slots(),
    };
    if !generated::valid_count(count) {
        return Err(format!("AC_SLOT_COUNT must be 1 to {}", generated::maximum_slots()).into());
    }
    Ok(usize::try_from(count)?)
}
fn git(directory: &Path, args: &[&str]) -> Result<Vec<u8>> {
    git_logged(&crate::host_output::directory(), directory, args)
}

fn git_step(args: &[&str]) -> &'static str {
    match args.first().copied() {
        Some("branch") => "git branch",
        Some("cat-file") => "git cat-file",
        Some("checkout") => "git checkout",
        Some("clean") => "git clean",
        Some("clone") => "git clone",
        Some("diff") => "git diff",
        Some("for-each-ref") => "git for-each-ref",
        Some("ls-files") => "git ls-files",
        Some("merge") => "git merge",
        Some("merge-base") => "git merge-base",
        Some("rev-parse") => "git rev-parse",
        Some("show") => "git show",
        Some("status") => "git status",
        Some("worktree") => "git worktree",
        _ => "git",
    }
}

pub(crate) fn git_logged(logs: &Path, directory: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let output = Command::new("git")
        .arg("-C")
        .arg(directory)
        .args(args)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .output()?;
    if !output.status.success() {
        let heading = format!("git {} in {}\n", args.join(" "), directory.display());
        let raw = [output.stdout, output.stderr].concat();
        let step = git_step(args);
        let failure =
            crate::host_output::HostFailure::keep(logs, step, output.status.code(), &heading, &raw);
        return Err(failure.into());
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

fn lock(root: &Path) -> Result<fs::File> {
    fs::create_dir_all(root)?;
    let file = fs::File::create(root.join("lock"))?;
    file.lock()?;
    Ok(file)
}

fn locked<T>(root: &Path, act: impl FnOnce(&mut State) -> Result<T>) -> Result<T> {
    let _lock = lock(root)?;
    let mut state = load(root)?;
    let count = count()?;
    if state.slots.len() < count {
        state.slots.resize_with(count, Slot::default);
    }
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
        &["ls-tree", "--full-tree", commit, "--", ".worker"],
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
    fs::create_dir_all(directory)?;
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
            let root = directory.parent().ok_or("A slot lies in its root")?;
            crate::conversations::retire_slot_hooks(root, tree.strip_prefix(root)?)?;
            fs::remove_dir_all(&tree)?;
        }
        git(repository, &["worktree", "prune"])?;
        let tree = tree.to_str().ok_or("The slot path must be UTF-8")?;
        git(repository, &["worktree", "add", "--detach", tree, commit])?;
    }
    // Git clean may leave ignored metadata. Never pass it to another holder.
    if let Err(e) = fs::remove_dir_all(tree.join(".worker"))
        && e.kind() != std::io::ErrorKind::NotFound
    {
        return Err(e.into());
    }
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
    let checked = format!("{revision}^{{commit}}");
    let commit = line(repository, &["rev-parse", "--verify", &checked])?;
    if tracked_worker_commit(repository, &commit)? {
        return Err(
            format!("Slot preparation refused: repository tracks .worker at {commit}").into(),
        );
    }
    let root = root()?;
    let count = count()?;
    locked(&root, |state| {
        // The flags show what this claim observes; an untried slot's older failure is not shown.
        for slot in &mut state.slots {
            slot.prepare_failed = false;
        }
        let mut unavailable = occupancy(state, count);
        let slots = &mut state.slots[..unavailable.len()];
        let mut errors = Vec::new();
        while let Some(index) = generated::choose(&unavailable).map(|i| i as usize) {
            let slot = &mut slots[index];
            let number = index + 1;
            let directory = root.join(number.to_string());
            if let Err(error) = prepare(repository, &shared_directory, &directory, &commit) {
                unavailable[index] = true;
                slot.prepare_failed = true;
                errors.push(format!(
                    "Slot {number} could not be prepared and stays free: {error}"
                ));
                continue;
            }
            errors.iter().for_each(|error| eprintln!("{error}"));
            slot.generation += 1;
            slot.holder = Some(Holder {
                owner: owner.into(),
            });
            return Ok(json!({
                "slot": number, "token": format!("{number}.{}", slot.generation),
                "tree": directory.join("tree"), "scratch": directory.join("scratch"), "commit": commit,
            }));
        }
        if !errors.is_empty() {
            return Err(errors.join("\n").into());
        }
        let holders: Vec<_> = slots
            .iter()
            .zip(1..)
            .filter_map(|(s, n)| Some(format!("slot {n} is held by {}", s.holder.as_ref()?.owner)))
            .collect();
        Err(format!(
            "No work slot is free: {}. Ask a holder to release; `ac slot list` shows each token, and a clean tree does not show that its holder has stopped, so confirm with the holder or its delegator before releasing another's claim.",
            holders.join("; ")
        ).into())
    })
}

pub(crate) fn parse_token(token: &str) -> Option<(usize, u64)> {
    let (slot, generation) = token.split_once('.')?;
    let slot = slot.parse().ok()?;
    (slot > 0).then_some((slot, generation.parse().ok()?))
}

fn current(state: &mut State, (number, generation): (usize, u64)) -> Result<&mut Slot> {
    let slot = state
        .slots
        .get_mut(number - 1)
        .ok_or("TOKEN names no slot")?;
    let same = slot.generation == generation;
    if generated::step(slot.holder.is_some(), same, Action::Release).is_none() {
        return Err(
            format!("Slot {number} is no longer this token's claim; nothing changed.").into(),
        );
    }
    Ok(slot)
}

pub(crate) fn release(token: &str, discard: bool) -> Result<Value> {
    let claim @ (number, _) = parse_token(token).ok_or("TOKEN is the token that claim returned")?;
    let root = root()?;
    locked(&root, |state| {
        let slot = current(state, claim)?;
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
        let (megabytes, trimmed) = cache::trim(&directory, &tree)?;
        // Leave tracked or unreadable metadata alone. Preparation checks cleanup before reuse.
        let tracked = tree.exists() && tree_has_tracked_worker(&tree).unwrap_or(true);
        if !tracked {
            let _ = fs::remove_dir_all(tree.join(".worker"));
        }
        slot.holder = None;
        Ok(json!({"released": true, "megabytes": megabytes, "caches_dropped": trimmed}))
    })
}

fn read_state(root: &Path) -> Result<State> {
    existing(root)?.ok_or_else(|| {
        let file = root.join("state.json");
        format!("Missing slot inventory {}", file.display()).into()
    })
}

pub(crate) fn held_owners() -> Result<Vec<String>> {
    Ok(read_state(&root()?)?
        .slots
        .into_iter()
        .filter_map(|slot| slot.holder.map(|holder| holder.owner))
        .collect())
}

/// Protect local files against reuse. No network or child commands under this lock.
pub(crate) fn with_claim<T>(token: &str, act: impl FnOnce(&str) -> T) -> Result<T> {
    let root = root()?;
    let _lock = lock(&root)?;
    let mut state = read_state(&root)?;
    current(&mut state, parse_token(token).ok_or("Invalid slot token")?)?;
    if let Some(id) = state.inventory {
        return Ok(act(&id));
    }
    let id = new_inventory()?;
    state.inventory = Some(id.clone());
    save(&root, &state)?;
    Ok(act(&id))
}

/// One slot as a sweep sees it: number, generation and holder.
pub(crate) struct SlotSnapshot {
    pub number: usize,
    pub generation: u64,
    pub holder: Option<String>,
}

/// One read of the inventory: identity plus slots, for the sweep.
pub(crate) fn owners() -> Result<(Option<String>, Vec<SlotSnapshot>)> {
    let state = read_state(&root()?)?;
    let map = |(index, slot): (usize, &Slot)| SlotSnapshot {
        number: index + 1,
        generation: slot.generation,
        holder: slot.holder.as_ref().map(|h| h.owner.clone()),
    };
    let slots = state.slots.iter().enumerate().map(map).collect();
    Ok((state.inventory, slots))
}

// Claim and readers share the configured prefix. Uncreated slots start free.
fn occupancy(state: &State, count: usize) -> Vec<bool> {
    (0..count)
        .map(|i| state.slots.get(i).is_some_and(|slot| slot.holder.is_some()))
        .collect()
}

pub(crate) fn availability() -> Result<(usize, usize)> {
    let root = root()?;
    let _lock = lock(&root)?;
    let mask = occupancy(&load(&root)?, count()?);
    Ok((generated::vacancies(&mask) as usize, mask.len()))
}

pub(crate) fn list() -> Result<Value> {
    let root = root()?;
    let _lock = lock(&root)?;
    read(&root)
}

/// The slots as last saved, for a board read: it neither waits for a claim preparing its
/// tree nor creates anything, and `save` replaces the record whole, so it reads one state.
pub(crate) fn peek() -> Result<Value> {
    read(&root()?)
}

/// The slot record as last saved, for a board's validator: each claim raises a generation in it.
pub(crate) fn stamp() -> Option<Vec<u8>> {
    fs::read(root().ok()?.join("state.json")).ok()
}

/// The slot record as starters read it: a missing record holds nothing.
fn load(root: &Path) -> Result<State> {
    Ok(existing(root)?.unwrap_or_default())
}

fn existing(root: &Path) -> Result<Option<State>> {
    let record = root.join("state.json");
    match fs::read(&record) {
        Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes).map_err(|error| {
            format!(
                "{} is damaged ({error}). Moving it aside frees every slot, so the next claim resets each tree and earlier tokens work again: do it only after every holder has committed its work, and have holders claim again.",
                record.display()
            )
        })?)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn read(root: &Path) -> Result<Value> {
    let state = load(root)?;
    let slots: Vec<_> = (0..state.slots.len().max(count()?))
        .map(|index| {
            let number = index + 1;
            let slot = state.slots.get(index);
            let holder = slot.and_then(|slot| slot.holder.as_ref());
            json!({
                "slot": number,
                "prepare_failed": slot.is_some_and(|s| s.prepare_failed),
                "owner": holder.map(|holder| &holder.owner),
                "token": slot.filter(|_| holder.is_some()).map(|slot| format!("{number}.{}", slot.generation)),
                "tree": root.join(number.to_string()).join("tree"),
            })
        })
        .collect();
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
