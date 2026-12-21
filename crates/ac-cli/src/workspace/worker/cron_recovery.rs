use super::cron_observe::{Host, Observe};
use super::{Result, slots};
use serde_json::{Value, json};
use std::{fs, path::Path};

pub(super) fn lock() -> Result<fs::File> {
    let root = slots::root()?;
    fs::create_dir_all(&root)?;
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(root.join("cron.lock"))?;
    file.lock()?;
    Ok(file)
}

fn marker(tree: &Path) -> Result<std::path::PathBuf> {
    Ok(tree
        .parent()
        .ok_or("Slot tree has no parent")?
        .join("cron-wake.json"))
}

pub(super) fn group_file(tree: &Path) -> Result<std::path::PathBuf> {
    Ok(marker(tree)?.with_extension("group"))
}

pub(super) fn supervise(group: &Path, argv: &[&str]) -> Result<()> {
    use std::io::Write;
    let staged = group.with_extension("group-new");
    let mut file = fs::File::create(&staged)?;
    write!(file, "{}", std::process::id())?;
    file.sync_all()?;
    fs::rename(staged, group)?;
    let status = match std::process::Command::new(argv[0])
        .args(&argv[1..])
        .status()
    {
        Ok(status) => status.code().unwrap_or(1),
        Err(error) => {
            eprintln!("Cannot launch {}: {error}", argv[0]);
            127
        }
    };
    std::process::exit(status);
}

pub(super) fn owner(cli: &str) -> Result<String> {
    owner_with(cli, &Host)
}

fn owner_with(cli: &str, observe: &dyn Observe) -> Result<String> {
    Ok(format!(
        "cron2-{}:{}:{cli}",
        observe.boot()?,
        observe.start()?
    ))
}

pub(super) fn starting(tree: &Path, token: &str, owner: &str) -> Result<()> {
    starting_with(tree, token, owner, &Host)
}

fn starting_with(tree: &Path, token: &str, owner: &str, observe: &dyn Observe) -> Result<()> {
    let boot = observe.boot()?;
    let start = observe.start()?;
    let path = marker(tree)?;
    let group = group_file(tree)?;
    if group.exists() {
        return Err("Slot retains an earlier cron process marker".into());
    }
    let staged = path.with_extension("new");
    let mut file = fs::File::create(&staged)?;
    use std::io::Write;
    write!(
        file,
        "{}",
        json!({"token":token,"owner":owner,"boot":boot,"start":start,"phase":"starting"})
    )?;
    file.sync_all()?;
    fs::rename(staged, path)?;
    Ok(())
}

#[cfg(test)]
pub(super) fn spawned(tree: &Path, pid: u32) -> Result<()> {
    fs::write(group_file(tree)?, pid.to_string())?;
    Ok(())
}

pub(super) struct Recovery {
    pub released: Vec<String>,
    pub held: Vec<Value>,
    pub live: usize,
    pub unknown: usize,
    pub pending: usize,
}

impl Recovery {
    pub(super) fn quiet(&self) -> bool {
        self.live == 0 && self.unknown == 0
    }
}

const PENDING: std::time::Duration = std::time::Duration::from_secs(300);

#[derive(Debug, PartialEq)]
pub(super) enum Disposition {
    Released,
    Live { pending: bool },
    Unrelated(String),
    Kept(String),
    Unknown(String),
}

fn dispose(slot: &Value, owner: &str, observe: &dyn Observe) -> Disposition {
    match recover_slot(slot, owner, observe) {
        Ok(disposition) => disposition,
        Err(reason) => Disposition::Unknown(reason.to_string()),
    }
}

pub(super) fn settle(token: &str) -> Result<Disposition> {
    settle_with(token, &Host)
}

fn settle_with(token: &str, observe: &dyn Observe) -> Result<Disposition> {
    let inventory = slots::list()?;
    let slot = inventory["slots"]
        .as_array()
        .ok_or("Slot list is unreadable")?
        .iter()
        .find(|slot| slot["token"] == token);
    Ok(
        match slot.and_then(|slot| Some((slot, slot["owner"].as_str()?))) {
            Some((slot, owner)) if owner.starts_with("cron2-") => dispose(slot, owner, observe),
            _ => Disposition::Released,
        },
    )
}

pub(super) fn recover() -> Result<Recovery> {
    recover_with(&Host)
}

fn recover_with(observe: &dyn Observe) -> Result<Recovery> {
    let inventory = slots::list()?;
    let mut recovery = Recovery {
        released: Vec::new(),
        held: Vec::new(),
        live: 0,
        unknown: 0,
        pending: 0,
    };
    for slot in inventory["slots"]
        .as_array()
        .ok_or("Slot list is unreadable")?
    {
        let Some(owner) = slot["owner"].as_str().filter(|o| o.starts_with("cron2-")) else {
            continue;
        };
        let token = slot["token"].as_str().unwrap_or("unknown");
        match dispose(slot, owner, observe) {
            Disposition::Released => recovery.released.push(token.to_owned()),
            Disposition::Live { pending } => {
                recovery.live += 1;
                recovery.pending += usize::from(pending);
                recovery.held.push(
                    json!({"token": token, "state": "live", "reason": "still has a live process"}),
                );
            }
            Disposition::Unrelated(reason) => recovery
                .held
                .push(json!({"token": token, "state": "unrelated", "reason": reason})),
            Disposition::Kept(reason) => recovery
                .held
                .push(json!({"token": token, "state": "kept", "reason": reason})),
            Disposition::Unknown(reason) => {
                recovery.unknown += 1;
                recovery
                    .held
                    .push(json!({"token": token, "state": "unknown", "reason": reason}));
            }
        }
    }
    Ok(recovery)
}

enum Busy {
    Idle,
    Own,
    Unrelated,
}

/// A process that began before the wake that claimed the slot, or in an earlier boot, is not
/// the wake's work: it is reported and never signalled, but it does not stop later wakes.
fn busy(
    observe: &dyn Observe,
    tree: &Path,
    boot: &str,
    start: u64,
    group: Option<i32>,
) -> Result<Busy> {
    let same_boot = boot == observe.boot()?;
    if let Some(group) = group
        && same_boot
        && observe.group_live(group)?
    {
        return Ok(Busy::Own);
    }
    Ok(
        match observe.tree_oldest(tree, if same_boot { start } else { 0 })? {
            None => Busy::Idle,
            Some(began) if !same_boot || began < start => Busy::Unrelated,
            Some(_) => Busy::Own,
        },
    )
}

fn recover_slot(slot: &Value, owner: &str, observe: &dyn Observe) -> Result<Disposition> {
    let token = slot["token"].as_str().ok_or("Cron slot has no token")?;
    let tree = Path::new(slot["tree"].as_str().ok_or("Cron slot has no tree")?);
    let path = marker(tree)?;
    let mut parts = owner.trim_start_matches("cron2-").split(':');
    let boot = parts.next().ok_or("Cron owner has no boot identity")?;
    let start: u64 = parts
        .next()
        .ok_or("Cron owner has no start time")?
        .parse()?;
    let named_cli = parts.next().is_some() && parts.next().is_none();
    let record: Value = match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if !named_cli || group_file(tree)?.exists() {
                return Err(format!("Cron slot {token} has uncertain ownership").into());
            }
            json!({"owner":owner,"token":token,"phase":"starting","boot":boot,"start":start})
        }
        Err(e) => return Err(e.into()),
    };
    if record["owner"] != owner
        || record["token"] != token
        || record["phase"] != "starting"
        || record["boot"] != boot
        || record["start"] != start
    {
        return Err(format!("Cron slot {token} has uncertain ownership or launch state").into());
    }
    let group = group_file(tree)?;
    let process_group = match fs::read_to_string(&group) {
        Ok(pid) => Some(
            Some(pid.trim().parse::<i32>()?)
                .filter(|group| *group > 0)
                .ok_or("Cron group record names no process group")?,
        ),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    let found = busy(observe, tree, boot, start, process_group)?;
    if matches!(found, Busy::Unrelated) {
        return Ok(Disposition::Unrelated(
            "only an older process outside this wake's turn holds the slot, so it stays held and untouched".to_owned(),
        ));
    }
    if matches!(found, Busy::Own) {
        let pending = fs::metadata(&path)
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|written| written.elapsed().ok())
            .is_some_and(|age| age < PENDING);
        return Ok(Disposition::Live { pending });
    }
    Ok(match release(token, &path, &group) {
        Ok(()) => Disposition::Released,
        Err(reason) => Disposition::Kept(reason.to_string()),
    })
}

fn release(token: &str, path: &Path, group: &Path) -> Result<()> {
    slots::release(token, false)?;
    if path.exists() {
        fs::remove_file(path)?;
    }
    if group.exists() {
        fs::remove_file(group)?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "cron_recovery_tests.rs"]
mod tests;
