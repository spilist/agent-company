use super::{Result, slots};
use serde_json::{Value, json};
use std::{fs, path::Path};

fn disappeared(error: &std::io::Error) -> bool {
    error.kind() == std::io::ErrorKind::NotFound
        || error.raw_os_error() == Some(rustix::io::Errno::SRCH.raw_os_error())
}

const LOCK_WAIT: std::time::Duration = std::time::Duration::from_secs(60);

pub(super) struct LockBusy;

impl std::fmt::Display for LockBusy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Cron lock stayed busy for {}s", LOCK_WAIT.as_secs())
    }
}

impl std::fmt::Debug for LockBusy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(self, f)
    }
}

impl std::error::Error for LockBusy {}

pub(super) fn lock() -> Result<fs::File> {
    lock_within(LOCK_WAIT)
}

fn lock_within(wait: std::time::Duration) -> Result<fs::File> {
    let root = slots::root()?;
    fs::create_dir_all(&root)?;
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(root.join("cron.lock"))?;
    let began = std::time::Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(std::fs::TryLockError::WouldBlock) if began.elapsed() < wait => {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            Err(std::fs::TryLockError::WouldBlock) => return Err(Box::new(LockBusy)),
            Err(std::fs::TryLockError::Error(error)) => return Err(error.into()),
        }
    }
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
    let boot = fs::read_to_string("/proc/sys/kernel/random/boot_id")?;
    let start = start_ticks(&fs::read_to_string("/proc/self/stat")?)?;
    Ok(format!("cron2-{}:{start}:{cli}", boot.trim()))
}

pub(super) fn starting(tree: &Path, token: &str, owner: &str, ready: &[String]) -> Result<()> {
    let boot = fs::read_to_string("/proc/sys/kernel/random/boot_id")?;
    let start = start_ticks(&fs::read_to_string("/proc/self/stat")?)?;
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
        json!({"token":token,"owner":owner,"boot":boot.trim(),"start":start,"phase":"starting","ready":ready})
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

fn group_absent(record: &Value) -> Result<bool> {
    let boot = fs::read_to_string("/proc/sys/kernel/random/boot_id")?;
    let saved = record["boot"]
        .as_str()
        .ok_or("Cron marker has no boot identity")?;
    let group = record["group"]
        .as_i64()
        .and_then(|p| i32::try_from(p).ok())
        .ok_or("Cron marker has no process group")?;
    if saved != boot.trim() {
        return Ok(true);
    }
    for entry in fs::read_dir("/proc")? {
        let entry = entry?;
        if entry.file_name().to_string_lossy().parse::<u32>().is_err() {
            continue;
        }
        let stat = match fs::read_to_string(entry.path().join("stat")) {
            Ok(s) => s,
            Err(e) if disappeared(&e) => continue,
            Err(e) => return Err(e.into()),
        };
        let tail = stat.rsplit_once(')').ok_or("Unreadable process stat")?.1;
        let mut fields = tail.split_whitespace();
        let state = fields.next().ok_or("Missing process state")?;
        let _parent = fields.next().ok_or("Missing process parent")?;
        let process_group: i32 = fields.next().ok_or("Missing process group")?.parse()?;
        if process_group == group && state != "Z" && state != "X" {
            return Ok(false);
        }
    }
    Ok(true)
}

fn start_ticks(stat: &str) -> Result<u64> {
    Ok(stat
        .rsplit_once(')')
        .ok_or("Unreadable process stat")?
        .1
        .split_whitespace()
        .nth(19)
        .ok_or("Missing process start")?
        .parse()?)
}

fn unrelated(own: bool, holder: Option<(u32, u64)>, wake_start: u64) -> Option<String> {
    holder
        .filter(|(_, ticks)| !own && *ticks < wake_start)
        .map(|(pid, ticks)| describe_holder(pid, ticks))
}

fn describe_holder(pid: u32, ticks: u64) -> String {
    let name = fs::read_to_string(format!("/proc/{pid}/comm")).unwrap_or_default();
    let began = fs::read_to_string("/proc/stat")
        .ok()
        .and_then(|stat| {
            stat.lines()
                .find_map(|line| line.strip_prefix("btime ")?.trim().parse::<u64>().ok())
        })
        .map(|boot| boot + ticks / 100);
    format!(
        "pid {pid} ({}) started at unix time {}",
        name.trim(),
        began.map_or("unknown".to_owned(), |t| t.to_string())
    )
}

fn tree_holder(tree: &Path, record: &Value) -> Result<Option<(u32, u64)>> {
    use std::os::unix::fs::MetadataExt;
    let uid = rustix::process::geteuid().as_raw();
    let mut start = record["start"]
        .as_u64()
        .ok_or("Cron marker has no start time")?;
    if record["boot"].as_str()
        != Some(fs::read_to_string("/proc/sys/kernel/random/boot_id")?.trim())
    {
        start = 0;
    }
    let mut oldest = None;
    for entry in fs::read_dir("/proc")? {
        let entry = entry?;
        if entry.file_name().to_string_lossy().parse::<u32>().is_err() {
            continue;
        }
        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(e) if disappeared(&e) => continue,
            Err(e) => return Err(e.into()),
        };
        if meta.uid() != uid {
            continue;
        }
        match fs::read_link(entry.path().join("cwd")) {
            Ok(cwd) if cwd.starts_with(tree) => {
                let pid = entry.file_name().to_string_lossy().parse()?;
                let stat = match fs::read_to_string(entry.path().join("stat")) {
                    Ok(stat) => stat,
                    Err(gone) if disappeared(&gone) => continue,
                    Err(other) => return Err(other.into()),
                };
                let ticks = start_ticks(&stat)?;
                if oldest.is_none_or(|(_, seen)| ticks < seen) {
                    oldest = Some((pid, ticks));
                }
            }
            Ok(_) => (),
            Err(e) if disappeared(&e) => (),
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                let stat = match fs::read_to_string(entry.path().join("stat")) {
                    Ok(stat) => stat,
                    Err(gone) if disappeared(&gone) => continue,
                    Err(other) => return Err(other.into()),
                };
                if start_ticks(&stat)? >= start {
                    return Err(e.into());
                }
            }
            Err(e) => return Err(e.into()),
        }
    }
    Ok(oldest)
}

pub(super) struct Recovery {
    pub released: Vec<String>,
    pub held: Vec<Value>,
    pub unrelated: Vec<Value>,
    pub live: usize,
    pub pending: usize,
    starting: Vec<(u64, Vec<String>)>,
}

impl Recovery {
    /// Counts the young wakes still waiting for a task they were woken for.
    /// A listed task that left the ready list is charged to the oldest wake
    /// listing it, and only that wake stops waiting; the others keep waiting
    /// for what remains ready.
    pub(super) fn cover(&mut self, ready: &[String]) {
        self.starting.sort();
        let mut taken: Vec<&String> = Vec::new();
        let mut pending = 0;
        for (_, listed) in &self.starting {
            let own = listed
                .iter()
                .find(|id| !ready.contains(id) && !taken.contains(id));
            if let Some(id) = own {
                taken.push(id);
            } else if listed.iter().any(|id| ready.contains(id)) {
                pending += 1;
            }
        }
        self.pending = pending;
    }
}

const PENDING: std::time::Duration = std::time::Duration::from_secs(300);

#[derive(Debug, PartialEq)]
pub(super) enum Disposition {
    Released,
    Live {
        starting: Option<(u64, Vec<String>)>,
        unrelated: Option<String>,
    },
    Kept(String),
}

fn dispose(slot: &Value, owner: &str) -> Disposition {
    match recover_slot(slot, owner) {
        Ok(disposition) => disposition,
        Err(reason) => Disposition::Kept(reason.to_string()),
    }
}

pub(super) fn settle(token: &str) -> Result<Disposition> {
    let inventory = slots::list()?;
    let slot = inventory["slots"]
        .as_array()
        .ok_or("Slot list is unreadable")?
        .iter()
        .find(|slot| slot["token"] == token);
    Ok(
        match slot.and_then(|slot| Some((slot, slot["owner"].as_str()?))) {
            Some((slot, owner)) if owner.starts_with("cron2-") => dispose(slot, owner),
            _ => Disposition::Released,
        },
    )
}

pub(super) fn recover() -> Result<Recovery> {
    let inventory = slots::list()?;
    let mut recovery = Recovery {
        released: Vec::new(),
        held: Vec::new(),
        unrelated: Vec::new(),
        live: 0,
        pending: 0,
        starting: Vec::new(),
    };
    for slot in inventory["slots"]
        .as_array()
        .ok_or("Slot list is unreadable")?
    {
        let Some(owner) = slot["owner"].as_str().filter(|o| o.starts_with("cron2-")) else {
            continue;
        };
        let token = slot["token"].as_str().unwrap_or("unknown");
        match dispose(slot, owner) {
            Disposition::Released => recovery.released.push(token.to_owned()),
            Disposition::Live {
                starting,
                unrelated,
            } => {
                recovery.live += 1;
                recovery.starting.extend(starting);
                if let Some(process) = unrelated {
                    recovery
                        .unrelated
                        .push(json!({"token": token, "process": process}));
                }
            }
            Disposition::Kept(reason) => recovery
                .held
                .push(json!({"token": token, "reason": reason})),
        }
    }
    Ok(recovery)
}

fn recover_slot(slot: &Value, owner: &str) -> Result<Disposition> {
    let token = slot["token"].as_str().ok_or("Cron slot has no token")?;
    let tree = Path::new(slot["tree"].as_str().ok_or("Cron slot has no tree")?);
    let path = marker(tree)?;
    let mut record: Value = match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let mut parts = owner.trim_start_matches("cron2-").split(':');
            let boot = parts.next().ok_or("Cron owner has no boot identity")?;
            let start: u64 = parts
                .next()
                .ok_or("Cron owner has no start time")?
                .parse()?;
            if parts.next().is_none() || parts.next().is_some() || group_file(tree)?.exists() {
                return Err(format!("Cron slot {token} has uncertain ownership").into());
            }
            json!({"owner":owner,"token":token,"phase":"starting","boot":boot,"start":start})
        }
        Err(e) => return Err(e.into()),
    };
    if record["owner"] != owner || record["token"] != token || record["phase"] != "starting" {
        return Err(format!("Cron slot {token} has uncertain ownership or launch state").into());
    }
    let group = group_file(tree)?;
    let has_group = match fs::read_to_string(&group) {
        Ok(pid) => {
            record["group"] = json!(pid.trim().parse::<i32>()?);
            true
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(e) => return Err(e.into()),
    };
    let own = has_group && !group_absent(&record)?;
    let holder = tree_holder(tree, &record)?;
    if own || holder.is_some() {
        let young = fs::metadata(&path)
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|written| written.elapsed().ok())
            .is_some_and(|age| age < PENDING);
        let listed: Vec<&str> = record["ready"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let starting = (young && !listed.is_empty()).then(|| {
            (
                record["start"].as_u64().unwrap_or(0),
                listed.iter().map(|id| (*id).to_owned()).collect(),
            )
        });
        let same_boot = record["boot"].as_str()
            == Some(fs::read_to_string("/proc/sys/kernel/random/boot_id")?.trim());
        let wake_start = if same_boot {
            record["start"].as_u64().unwrap_or(0)
        } else {
            u64::MAX
        };
        let unrelated = unrelated(own, holder, wake_start);
        return Ok(Disposition::Live {
            starting,
            unrelated,
        });
    }
    slots::release(token, false)?;
    if path.exists() {
        fs::remove_file(path)?;
    }
    if group.exists() {
        fs::remove_file(group)?;
    }
    Ok(Disposition::Released)
}

#[cfg(test)]
#[path = "cron_recovery_test.rs"]
mod tests;
