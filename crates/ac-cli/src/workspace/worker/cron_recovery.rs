use super::cron_observe::{Host, Observe};
use super::cron_work::Stopped;
use super::{Result, slots};
use serde_json::{Value, json};
use std::{collections::BTreeSet, fs, path::Path};

pub(super) const TASKS_ENV: &str = "AC_CRON_TASKS";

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

pub(super) fn tasks_file(tree: &Path) -> Result<std::path::PathBuf> {
    Ok(marker(tree)?.with_extension("tasks"))
}

fn branch(tree: &Path) -> Result<String> {
    let head = slots::line(tree, &["rev-parse", "--abbrev-ref", "HEAD"])?;
    if head != "HEAD" {
        return Ok(head);
    }
    let git = slots::line(tree, &["rev-parse", "--absolute-git-dir"])?;
    let launched = fs::metadata(marker(tree)?)?.modified()?;
    for state in ["rebase-merge", "rebase-apply"] {
        let path = Path::new(&git).join(state).join("head-name");
        match fs::read_to_string(&path) {
            Ok(name) if fs::metadata(&path)?.modified()? >= launched => {
                return Ok(name.trim().trim_start_matches("refs/heads/").to_owned());
            }
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => (),
        }
    }
    slots::line(tree, &["rev-parse", "--abbrev-ref", "HEAD"])
}

pub(super) fn note(request: &Value) -> Result<()> {
    mark('-', request)
}

pub(super) fn retract(request: &Value) -> Result<()> {
    mark('+', request)
}

fn mark(sign: char, request: &Value) -> Result<()> {
    use std::io::Write;
    let Some(path) = std::env::var_os(TASKS_ENV) else {
        return Ok(());
    };
    let task = request["command"]["task"].as_str().unwrap_or_default();
    fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)?
        .write_all(format!("{sign}{task}\n").as_bytes())?;
    Ok(())
}

pub(super) fn record(slot: &Value) -> Option<Value> {
    let path = marker(Path::new(slot["tree"].as_str()?)).ok()?;
    let record: Value = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    let same = record["token"] == slot["token"] && record["owner"] == slot["owner"];
    same.then_some(record)
}

pub(super) fn holding(slot: &Value) -> BTreeSet<String> {
    let mut tasks = named(slot);
    if !tasks.is_empty() {
        let gone = turn(slot)
            .and_then(|(boot, _, group)| ended(&Host, &boot, group))
            .is_ok_and(|(_, _, gone)| gone);
        tasks.retain(|_| super::generated::cron_covers(gone, true, true, false, false, false));
    }
    tasks
}

fn named(slot: &Value) -> BTreeSet<String> {
    let (Some(record), Some(tree)) = (record(slot), slot["tree"].as_str()) else {
        return BTreeSet::new();
    };
    let handed = record["handed"].as_str().map(str::to_owned);
    let noted = tasks_file(Path::new(tree)).and_then(|path| Ok(fs::read_to_string(path)?));
    let mut written = Vec::new();
    for line in noted.unwrap_or_default().lines() {
        if let Some(task) = line.strip_prefix('-') {
            written.push(task.to_owned());
        } else if let Some(at) = written
            .iter()
            .rposition(|t| line.strip_prefix('+') == Some(t))
        {
            written.remove(at);
        }
    }
    handed.into_iter().chain(written).collect()
}

#[derive(Debug, Default, PartialEq)]
pub(super) struct Cover {
    pub unknown: bool,
    pub(super) tracked: bool,
    pub(super) recording: bool,
    pub(super) named: BTreeSet<String>,
    pub(super) before: BTreeSet<String>,
    pub(super) branch: String,
}

impl Cover {
    pub(super) fn covers(&self, stopped: &Stopped) -> bool {
        super::generated::cron_covers(
            false,
            self.tracked,
            self.named.contains(&stopped.task) || self.branch == stopped.handoff,
            self.recording,
            !self.before.contains(&stopped.sortie),
            stopped.fresh,
        )
    }

    fn read(slot: &Value) -> Self {
        let mut cover = Cover::default();
        let tree = Path::new(slot["tree"].as_str().unwrap_or_default());
        let record = record(slot).unwrap_or_default();
        let Some(before) = record["before"].as_array() else {
            return cover;
        };
        let Ok(branch) = branch(tree) else {
            return cover;
        };
        cover.branch = branch;
        cover.tracked = true;
        cover.before = before
            .iter()
            .filter_map(|sortie| sortie.as_str().map(str::to_owned))
            .collect();
        let noted = tasks_file(tree).and_then(|path| Ok(fs::metadata(path)?.len()));
        cover.recording = noted.is_ok_and(|bytes| bytes > 0);
        cover.named = named(slot);
        cover
    }
}

pub(super) fn supervise(group: &Path, argv: &[&str]) -> Result<()> {
    use std::io::Write;
    #[cfg(target_os = "linux")]
    rustix::thread::set_no_new_privs(true)?;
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

pub(super) fn starting(
    tree: &Path,
    token: &str,
    owner: &str,
    handed: Option<&str>,
    before: &[String],
    log: &Path,
) -> Result<()> {
    starting_with(tree, token, owner, (handed, before), log, &Host)
}

fn starting_with(
    tree: &Path,
    token: &str,
    owner: &str,
    (handed, before): (Option<&str>, &[String]),
    log: &Path,
    observe: &dyn Observe,
) -> Result<()> {
    let boot = observe.boot()?;
    let start = observe.start()?;
    let path = marker(tree)?;
    let group = group_file(tree)?;
    if group.exists() && record(&json!({"tree":tree,"token":token,"owner":owner})).is_some() {
        return Err("Slot retains an earlier cron process marker".into());
    }
    remove(&group)?;
    remove(&tasks_file(tree)?)?;
    let staged = path.with_extension("new");
    let mut file = fs::File::create(&staged)?;
    use std::io::Write;
    write!(
        file,
        "{}",
        json!({"token":token,"owner":owner,"boot":boot,"start":start,"phase":"starting","handed":handed,"before":before,"log":log})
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
    pub covers: Vec<Cover>,
}

impl Recovery {
    pub(super) fn quiet(&self, stopped: &Stopped) -> bool {
        let covered = |unknown| {
            self.covers
                .iter()
                .any(|c| c.unknown == unknown && c.covers(stopped))
        };
        super::generated::cron_quiet(covered(false), covered(true))
    }

    pub(super) fn free(&self, board: &Value) -> Value {
        let mut free = board.clone();
        let actor = board["actor"].as_str().unwrap_or_default();
        for row in free["selection"].as_array_mut().into_iter().flatten() {
            let task = row["task"].as_str().unwrap_or_default();
            let branch = super::super::report_commit::handoff_branch(actor, task);
            let waits = row["phase"] == "waiting" && row["route"] == "mine";
            let held = self.covers.iter().any(|c| match c.tracked {
                true => c.named.contains(task) || c.branch == branch,
                false => waits,
            });
            if held && row["candidate"] == true {
                row["candidate"] = false.into();
                row["blocked"] = json!([{"code": "start_held"}]);
            }
        }
        free
    }
}

const PENDING: std::time::Duration = std::time::Duration::from_secs(300);

#[derive(Debug, PartialEq)]
pub(super) enum Disposition {
    Released,
    Live { pending: bool, gone: bool },
    Kept(String),
    Unknown(String),
}

fn dispose(slot: &Value, observe: &dyn Observe) -> Disposition {
    match recover_slot(slot, observe) {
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
            Some((slot, owner)) if owner.starts_with("cron2-") => dispose(slot, observe),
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
        covers: Vec::new(),
    };
    for slot in inventory["slots"]
        .as_array()
        .ok_or("Slot list is unreadable")?
    {
        if !(slot["owner"].as_str()).is_some_and(|owner| owner.starts_with("cron2-")) {
            continue;
        }
        let token = slot["token"].as_str().unwrap_or("unknown");
        match dispose(slot, observe) {
            Disposition::Released => recovery.released.push(token.to_owned()),
            Disposition::Live { pending, gone } => {
                recovery.live += 1;
                recovery.pending += usize::from(pending && !gone);
                if !gone {
                    recovery.covers.push(Cover::read(slot));
                }
                recovery.held.push(
                    json!({"token": token, "state": "live", "reason": "still has a live process"}),
                );
            }
            Disposition::Kept(reason) => recovery
                .held
                .push(json!({"token": token, "state": "kept", "reason": reason})),
            Disposition::Unknown(reason) => {
                recovery.unknown += 1;
                recovery.covers.push(Cover {
                    unknown: true,
                    ..Cover::default()
                });
                recovery
                    .held
                    .push(json!({"token": token, "state": "unknown", "reason": reason}));
            }
        }
    }
    Ok(recovery)
}

fn ended(observe: &dyn Observe, boot: &str, group: Option<i32>) -> Result<(bool, bool, bool)> {
    let same_boot = boot == observe.boot()?;
    let group_busy = match group {
        Some(group) if same_boot => observe.group_live(group)?,
        _ => false,
    };
    let gone = !group_busy && (!same_boot || group.is_some());
    Ok((same_boot, group_busy, gone))
}

fn busy(
    observe: &dyn Observe,
    tree: &Path,
    boot: &str,
    start: u64,
    group: Option<i32>,
) -> Result<(bool, bool)> {
    let (same_boot, group_busy, gone) = ended(observe, boot, group)?;
    let tree_busy = !group_busy && observe.tree_busy(tree, if same_boot { start } else { 0 })?;
    Ok((!super::generated::cron_release(group_busy, tree_busy), gone))
}

fn turn(slot: &Value) -> Result<(String, u64, Option<i32>)> {
    let owner = slot["owner"].as_str().ok_or("Cron slot has no owner")?;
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
    let record: Option<Value> = match fs::read(&path) {
        Ok(bytes) => Some(serde_json::from_slice(&bytes)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    let stale = record.as_ref().is_some_and(|r| r["token"] != token);
    let record = match record.filter(|_| !stale) {
        Some(record) => record,
        None if !named_cli || (!stale && group_file(tree)?.exists()) => {
            return Err(format!("Cron slot {token} has uncertain ownership").into());
        }
        None => json!({"owner":owner,"token":token,"phase":"starting","boot":boot,"start":start}),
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
        Ok(_) if stale => None,
        Ok(pid) => Some(
            Some(pid.trim().parse::<i32>()?)
                .filter(|group| *group > 0)
                .ok_or("Cron group record names no process group")?,
        ),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    Ok((boot.to_owned(), start, process_group))
}

fn recover_slot(slot: &Value, observe: &dyn Observe) -> Result<Disposition> {
    let (boot, start, process_group) = turn(slot)?;
    let token = slot["token"].as_str().ok_or("Cron slot has no token")?;
    let tree = Path::new(slot["tree"].as_str().ok_or("Cron slot has no tree")?);
    let path = marker(tree)?;
    let (held, gone) = busy(observe, tree, &boot, start, process_group)?;
    if held {
        let pending = fs::metadata(&path)
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|written| written.elapsed().ok())
            .is_some_and(|age| age < PENDING);
        return Ok(Disposition::Live { pending, gone });
    }
    Ok(match release(token, tree, &path, &group_file(tree)?) {
        Ok(()) => Disposition::Released,
        Err(reason) => Disposition::Kept(reason.to_string()),
    })
}

fn release(token: &str, tree: &Path, path: &Path, group: &Path) -> Result<()> {
    slots::release(token, false)?;
    let turn = [super::progress::CRON_MEMBER, super::progress::CRON_RECORD]
        .map(|name| super::progress::cron_file(tree, name));
    for file in turn.into_iter().flatten() {
        remove(&file)?;
    }
    remove(&path.with_extension("tasks"))?;
    remove(path)?;
    remove(group)
}

fn remove(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

#[cfg(test)]
#[path = "cron_recovery_tests.rs"]
mod tests;
