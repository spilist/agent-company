use super::{Result, slots};
use serde_json::{Value, json};
use std::{fs, path::Path};

fn disappeared(error: &std::io::Error) -> bool {
    error.kind() == std::io::ErrorKind::NotFound
        || error.raw_os_error() == Some(rustix::io::Errno::SRCH.raw_os_error())
}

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
    let boot = fs::read_to_string("/proc/sys/kernel/random/boot_id")?;
    let start = start_ticks(&fs::read_to_string("/proc/self/stat")?)?;
    Ok(format!("cron2-{}:{start}:{cli}", boot.trim()))
}

pub(super) fn starting(tree: &Path, token: &str, owner: &str, log: &Path) -> Result<()> {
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
        json!({"token":token,"owner":owner,"boot":boot.trim(),"start":start,"phase":"starting","log":log})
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

fn tree_idle(tree: &Path, record: &Value) -> Result<bool> {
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
            Ok(cwd) if cwd.starts_with(tree) => return Ok(false),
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
    Ok(true)
}

pub(super) struct Recovery {
    pub released: Vec<String>,
    pub held: Vec<Value>,
    pub live: usize,
    pub pending: usize,
}

const PENDING: std::time::Duration = std::time::Duration::from_secs(300);

#[derive(Debug, PartialEq)]
pub(super) enum Disposition {
    Released,
    Live { pending: bool },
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
        live: 0,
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
        match dispose(slot, owner) {
            Disposition::Released => recovery.released.push(token.to_owned()),
            Disposition::Live { pending } => {
                recovery.live += 1;
                recovery.pending += usize::from(pending);
                recovery
                    .held
                    .push(json!({"token": token, "reason": "still has a live process"}));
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
    if (has_group && !group_absent(&record)?) || !tree_idle(tree, &record)? {
        let pending = fs::metadata(&path)
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|written| written.elapsed().ok())
            .is_some_and(|age| age < PENDING);
        return Ok(Disposition::Live { pending });
    }
    slots::release(token, false)?;
    let turn = [super::progress::CRON_MEMBER, super::progress::CRON_RECORD]
        .map(|name| super::progress::cron_file(tree, name));
    for file in [Some(path), Some(group)].into_iter().chain(turn).flatten() {
        if file.exists() {
            fs::remove_file(file)?;
        }
    }
    Ok(Disposition::Released)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        os::unix::process::CommandExt,
        process::{Command, Stdio},
    };

    fn begin(tree: &Path, token: &str, owner: &str) {
        starting(tree, token, owner, Path::new("/dev/null")).unwrap();
    }

    #[test]
    fn subprocess_helper() {
        let Ok(mode) = std::env::var("AC_CRON_RECOVERY_TEST") else {
            return;
        };
        let root = std::path::PathBuf::from(std::env::var_os("AC_CRON_TEST_ROOT").unwrap());
        if mode == "start" {
            let _guard = lock().unwrap();
            let owner = owner(ac_agents::worker::TURNS[0].0).unwrap();
            let claim = slots::claim(&root.join("repo"), &owner, "HEAD").unwrap();
            let tree = Path::new(claim["tree"].as_str().unwrap());
            begin(tree, claim["token"].as_str().unwrap(), &owner);
            let child = Command::new("sleep")
                .arg("3")
                .current_dir("/")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .process_group(0)
                .spawn()
                .unwrap();
            spawned(tree, child.id()).unwrap();
            std::process::exit(0);
        }
        if mode == "own-edit" {
            let _guard = lock().unwrap();
            let owner = owner(ac_agents::worker::TURNS[0].0).unwrap();
            let claim = slots::claim(&root.join("repo"), &owner, "HEAD").unwrap();
            let token = claim["token"].as_str().unwrap();
            let tree = Path::new(claim["tree"].as_str().unwrap());
            begin(tree, token, &owner);
            spawned(tree, i32::MAX as u32).unwrap();
            fs::write(tree.join("left-by-the-turn"), "edit").unwrap();
            let Disposition::Kept(reason) = settle(token).unwrap() else {
                panic!("a slot with the turn's own edit was reported released");
            };
            assert!(reason.contains("left-by-the-turn"), "{reason}");
            let listed = slots::list().unwrap();
            assert!(
                listed["slots"][0]["owner"]
                    .as_str()
                    .unwrap()
                    .starts_with("cron2-")
            );
            fs::remove_file(tree.join("left-by-the-turn")).unwrap();
            assert_eq!(settle(token).unwrap(), Disposition::Released);
            assert!(slots::list().unwrap()["slots"][0]["owner"].is_null());
            return;
        }
        if mode == "live-group" {
            let _guard = lock().unwrap();
            let held = recover().unwrap().held;
            assert_eq!(held.len(), 1, "{held:?}");
            assert!(
                slots::list().unwrap()["slots"][0]["owner"]
                    .as_str()
                    .unwrap()
                    .starts_with("cron2-")
            );
            return;
        }
        if mode == "dirty" {
            let _guard = lock().unwrap();
            let owner = owner(ac_agents::worker::TURNS[0].0).unwrap();
            let claim = slots::claim(&root.join("repo"), &owner, "HEAD").unwrap();
            let tree = Path::new(claim["tree"].as_str().unwrap());
            begin(tree, claim["token"].as_str().unwrap(), &owner);
            spawned(tree, i32::MAX as u32).unwrap();
            fs::write(tree.join("uncommitted"), "keep me").unwrap();
            let held = recover().unwrap().held;
            assert_eq!(held.len(), 1, "{held:?}");
            assert!(held[0]["reason"].as_str().unwrap().contains("uncommitted"));
            assert!(tree.join("uncommitted").exists());
            fs::remove_file(tree.join("uncommitted")).unwrap();
            assert_eq!(recover().unwrap().released.len(), 1);
            return;
        }
        if mode == "starting" || mode == "unmarked" {
            let _guard = lock().unwrap();
            let owner = owner(ac_agents::worker::TURNS[0].0).unwrap();
            let claim = slots::claim(&root.join("repo"), &owner, "HEAD").unwrap();
            let tree = Path::new(claim["tree"].as_str().unwrap());
            if mode == "starting" {
                begin(tree, claim["token"].as_str().unwrap(), &owner);
            }
            assert_eq!(recover().unwrap().released.len(), 1);
            assert!(slots::list().unwrap()["slots"][0]["owner"].is_null());
            return;
        }
        if mode == "recover" {
            let _guard = lock().unwrap();
            assert_eq!(recover().unwrap().released.len(), 1);
            assert!(slots::list().unwrap()["slots"][0]["owner"].is_null());
        }
    }

    #[test]
    fn a_surviving_child_keeps_the_slot_until_it_exits_and_a_turns_own_edit_keeps_it_held() {
        exercise("start", "live-group");
    }

    fn exercise(start_mode: &str, active_mode: &str) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let repo = root.join("repo");
        fs::create_dir(&repo).unwrap();
        for args in [
            &["init", "-q"][..],
            &[
                "-c",
                "user.name=T",
                "-c",
                "user.email=fixture",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "init",
            ][..],
        ] {
            assert!(
                Command::new("git")
                    .arg("-C")
                    .arg(&repo)
                    .args(args)
                    .status()
                    .unwrap()
                    .success()
            );
        }
        let helper = |mode: &str| {
            Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "workspace::worker::cron_recovery::tests::subprocess_helper",
                    "--nocapture",
                ])
                .env("AC_CRON_RECOVERY_TEST", mode)
                .env("AC_CRON_TEST_ROOT", root)
                .env("AC_SLOTS", root.join("slots"))
                .env("AC_SLOT_COUNT", "1")
                .output()
                .unwrap()
        };
        let start = helper(start_mode);
        assert!(
            start.status.success(),
            "{}",
            String::from_utf8_lossy(&start.stderr)
        );
        let busy = helper(active_mode);
        assert!(
            busy.status.success(),
            "{}",
            String::from_utf8_lossy(&busy.stderr)
        );
        std::thread::sleep(std::time::Duration::from_secs(4));
        let recovered = helper("recover");
        assert!(
            recovered.status.success(),
            "{}{}",
            String::from_utf8_lossy(&recovered.stdout),
            String::from_utf8_lossy(&recovered.stderr)
        );
        let dirty = helper("dirty");
        assert!(
            dirty.status.success(),
            "{}{}",
            String::from_utf8_lossy(&dirty.stdout),
            String::from_utf8_lossy(&dirty.stderr)
        );
        for mode in ["own-edit", "starting", "unmarked"] {
            let result = helper(mode);
            assert!(
                result.status.success(),
                "{}{}",
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr)
            );
        }
    }
}
