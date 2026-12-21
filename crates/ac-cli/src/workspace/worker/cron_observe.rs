use super::Result;
#[cfg(target_os = "linux")]
use std::fs;
use std::path::Path;

#[cfg(target_os = "linux")]
fn disappeared(error: &std::io::Error) -> bool {
    error.kind() == std::io::ErrorKind::NotFound
        || error.raw_os_error() == Some(rustix::io::Errno::SRCH.raw_os_error())
}

#[cfg(target_os = "linux")]
pub(super) fn start_ticks(stat: &str) -> Result<u64> {
    Ok(stat
        .rsplit_once(')')
        .ok_or("Unreadable process stat")?
        .1
        .split_whitespace()
        .nth(19)
        .ok_or("Missing process start")?
        .parse()?)
}

pub(super) trait Observe {
    fn boot(&self) -> Result<String>;
    fn start(&self) -> Result<u64>;
    fn group_live(&self, group: i32) -> Result<bool>;
    fn tree_newest(&self, tree: &Path, since: u64) -> Result<Option<u64>>;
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
    fn tree_newest(&self, _tree: &Path, _since: u64) -> Result<Option<u64>> {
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
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn tree_newest(&self, tree: &Path, since: u64) -> Result<Option<u64>> {
        use std::os::unix::fs::MetadataExt;
        let uid = rustix::process::geteuid().as_raw();
        let mut newest: Option<u64> = None;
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
                    let stat = match fs::read_to_string(entry.path().join("stat")) {
                        Ok(stat) => stat,
                        Err(gone) if disappeared(&gone) => continue,
                        Err(other) => return Err(other.into()),
                    };
                    let ticks = start_ticks(&stat)?;
                    newest = Some(newest.map_or(ticks, |seen| seen.max(ticks)));
                }
                Ok(_) => (),
                Err(e) if disappeared(&e) => (),
                Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                    let stat = match fs::read_to_string(entry.path().join("stat")) {
                        Ok(stat) => stat,
                        Err(gone) if disappeared(&gone) => continue,
                        Err(other) => return Err(other.into()),
                    };
                    if start_ticks(&stat)? >= since {
                        return Err(e.into());
                    }
                }
                Err(e) => return Err(e.into()),
            }
        }
        Ok(newest)
    }
}
