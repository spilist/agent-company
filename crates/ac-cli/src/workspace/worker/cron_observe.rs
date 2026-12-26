use super::Result;
#[cfg(target_os = "linux")]
use std::fs;
use std::path::Path;
#[cfg(target_os = "linux")]
use std::path::PathBuf;

#[cfg(target_os = "linux")]
fn disappeared(error: &std::io::Error) -> bool {
    error.kind() == std::io::ErrorKind::NotFound
        || error.raw_os_error() == Some(rustix::io::Errno::SRCH.raw_os_error())
}

#[cfg(target_os = "linux")]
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

#[cfg(target_os = "linux")]
fn runs_in(process: &Path, group: i32) -> Result<bool> {
    let stat = match fs::read_to_string(process.join("stat")) {
        Ok(stat) => stat,
        Err(gone) if disappeared(&gone) => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    let tail = stat.rsplit_once(')').ok_or("Unreadable process stat")?.1;
    let mut fields = tail.split_whitespace();
    let state = fields.next().ok_or("Missing process state")?;
    let member: i32 = fields.nth(1).ok_or("Missing process group")?.parse()?;
    Ok(member == group && state != "Z" && state != "X")
}

pub(super) trait Observe {
    fn boot(&self) -> Result<String>;
    fn start(&self) -> Result<u64>;
    fn group_live(&self, group: i32) -> Result<bool>;
    fn tree_busy(&self, tree: &Path, since: u64) -> Result<bool>;
}

pub(super) struct Host;

#[cfg(not(target_os = "linux"))]
const UNOBSERVED: &str =
    "process observation needs Linux /proc, which this host lacks, so the slot's state is unknown";

#[cfg(not(target_os = "linux"))]
impl Observe for Host {
    fn boot(&self) -> Result<String> {
        Err(UNOBSERVED.into())
    }
    fn start(&self) -> Result<u64> {
        Err(UNOBSERVED.into())
    }
    fn group_live(&self, _group: i32) -> Result<bool> {
        Err(UNOBSERVED.into())
    }
    fn tree_busy(&self, _tree: &Path, _since: u64) -> Result<bool> {
        Err(UNOBSERVED.into())
    }
}

#[cfg(target_os = "linux")]
impl Observe for Host {
    fn boot(&self) -> Result<String> {
        Ok(fs::read_to_string("/proc/sys/kernel/random/boot_id")?
            .trim()
            .to_owned())
    }

    fn start(&self) -> Result<u64> {
        start_ticks(&fs::read_to_string("/proc/self/stat")?)
    }

    fn group_live(&self, group: i32) -> Result<bool> {
        let probed = rustix::process::Pid::from_raw(group).ok_or("No process group")?;
        match rustix::process::test_kill_process_group(probed) {
            Ok(()) | Err(rustix::io::Errno::PERM) => (),
            Err(rustix::io::Errno::SRCH) => return Ok(false),
            Err(error) => return Err(error.into()),
        }
        if runs_in(&Path::new("/proc").join(group.to_string()), group)? {
            return Ok(true);
        }
        for entry in fs::read_dir("/proc")? {
            let entry = entry?;
            let process = entry.file_name().to_string_lossy().parse::<u32>().is_ok();
            if process && runs_in(&entry.path(), group)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn tree_busy(&self, tree: &Path, since: u64) -> Result<bool> {
        let processes = fs::read_dir("/proc")?.filter_map(|entry| match entry {
            Ok(entry) => entry
                .file_name()
                .to_string_lossy()
                .parse::<u32>()
                .is_ok()
                .then(|| Ok(entry.path())),
            Err(error) => Some(Err(error)),
        });
        busy_among(processes, tree, since)
    }
}

#[cfg(target_os = "linux")]
fn outside_every_turn(status: &str) -> bool {
    status.lines().any(|line| line == "NoNewPrivs:\t0")
}

#[cfg(target_os = "linux")]
fn busy_among(
    processes: impl Iterator<Item = std::io::Result<PathBuf>>,
    tree: &Path,
    since: u64,
) -> Result<bool> {
    use std::os::unix::fs::MetadataExt;
    let uid = rustix::process::geteuid().as_raw();
    for process in processes {
        let process = process?;
        let meta = match fs::symlink_metadata(&process) {
            Ok(m) => m,
            Err(e) if disappeared(&e) => continue,
            Err(e) => return Err(e.into()),
        };
        if meta.uid() != uid {
            continue;
        }
        let denied = match fs::read_link(process.join("cwd")) {
            Ok(cwd) if cwd.starts_with(tree) => None,
            Ok(_) => continue,
            Err(e) if disappeared(&e) => continue,
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => Some(e),
            Err(e) => return Err(e.into()),
        };
        let stat = match fs::read_to_string(process.join("stat")) {
            Ok(stat) => stat,
            Err(gone) if disappeared(&gone) => continue,
            Err(other) => return Err(other.into()),
        };
        if start_ticks(&stat)? < since {
            continue;
        }
        let Some(denied) = denied else {
            return Ok(true);
        };
        match fs::read_to_string(process.join("status")) {
            Ok(status) if outside_every_turn(&status) => {}
            Ok(_) => return Err(denied.into()),
            Err(gone) if disappeared(&gone) => {}
            Err(other) => return Err(other.into()),
        }
    }
    Ok(false)
}

#[cfg(all(test, target_os = "linux"))]
#[path = "cron_observe_tests.rs"]
mod tests;
