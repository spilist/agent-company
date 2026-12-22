use serde::{Deserialize, Serialize};
use std::{
    fmt,
    io::Write,
    path::{Path, PathBuf},
};

const KEPT_LOGS: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Kind {
    Missing,
    Denied,
    Space,
    Memory,
    Network,
    Other,
}

impl Kind {
    pub(crate) fn of(raw: &str) -> Self {
        let text = raw.to_ascii_lowercase();
        let has = |needles: &[&str]| needles.iter().any(|needle| text.contains(needle));
        if has(&["no such file or directory", "os error 2)", "enoent"]) {
            Self::Missing
        } else if has(&["permission denied", "os error 13)", "eacces"]) {
            Self::Denied
        } else if has(&["no space left", "os error 28)", "enospc"]) {
            Self::Space
        } else if has(&["cannot allocate memory", "out of memory", "os error 12)"]) {
            Self::Memory
        } else if has(&[
            "econnreset",
            "etimedout",
            "enotfound",
            "econnrefused",
            "could not resolve host",
            "network",
            "timed out",
        ]) {
            Self::Network
        } else {
            Self::Other
        }
    }

    pub(crate) fn phrase(self) -> &'static str {
        match self {
            Self::Missing => ", a file or directory was missing",
            Self::Denied => ", permission was denied",
            Self::Space => ", the disk was full",
            Self::Memory => ", memory ran out",
            Self::Network => ", the network failed",
            Self::Other => "",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase", tag = "state", content = "name")]
pub(crate) enum Log {
    Kept(String),
    Empty,
    Unkept,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct HostFailure {
    step: &'static str,
    kind: Kind,
    exit: Option<i32>,
    log: Log,
}

pub(crate) fn directory() -> PathBuf {
    let absolute = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    absolute("XDG_STATE_HOME")
        .or_else(|| absolute("HOME").map(|home| home.join(".local/state")))
        .map_or_else(PathBuf::new, |root| root.join("agent-company/host-output"))
}

impl HostFailure {
    pub(crate) fn keep(
        dir: &Path,
        step: &'static str,
        exit: Option<i32>,
        heading: &str,
        raw: &[u8],
    ) -> Self {
        let log = if raw.iter().all(u8::is_ascii_whitespace) {
            Log::Empty
        } else {
            save(dir, heading.as_bytes(), raw).map_or(Log::Unkept, Log::Kept)
        };
        Self {
            step,
            kind: Kind::of(&String::from_utf8_lossy(raw)),
            exit,
            log,
        }
    }
}

fn save(dir: &Path, heading: &[u8], raw: &[u8]) -> std::io::Result<String> {
    use rustix::fs::{Mode, OFlags, openat, renameat, unlinkat};
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    if !dir.is_absolute() {
        return Err(std::io::Error::other(
            "host output directory must be absolute",
        ));
    }
    crate::storage::create_directory(dir)?;
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let folder = std::fs::File::from(rustix::fs::open(dir, flags, Mode::empty())?);
    let meta = folder.metadata()?;
    if meta.uid() != rustix::process::getuid().as_raw() || meta.permissions().mode() & 0o077 != 0 {
        return Err(std::io::Error::other(
            "host output directory is not private",
        ));
    }
    let digest = crate::storage::digest(&[heading, raw].concat());
    let name = format!("host-output-{}.log", &digest[..16]);
    let serial = NEXT.fetch_add(1, Ordering::Relaxed);
    let partial = format!(".{name}.{}.{serial}", std::process::id());
    let create =
        OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let file = openat(&folder, &partial, create, Mode::RUSR | Mode::WUSR)?;
    let written = (|| {
        let mut file = std::fs::File::from(file);
        file.write_all(heading)?;
        file.write_all(raw)?;
        file.sync_all()?;
        renameat(&folder, &partial, &folder, &name)?;
        Ok(())
    })();
    if let Err(error) = written {
        let _ = unlinkat(&folder, &partial, rustix::fs::AtFlags::empty());
        return Err(error);
    }
    prune(&folder);
    Ok(name)
}

fn generated(name: &str) -> bool {
    name.strip_prefix("host-output-")
        .and_then(|rest| rest.strip_suffix(".log"))
        .is_some_and(|hex| hex.len() == 16 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn prune(folder: &std::fs::File) {
    use rustix::fs::{AtFlags, Dir, statat, unlinkat};
    let Ok(entries) = Dir::read_from(folder) else {
        return;
    };
    let mut logs: Vec<_> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_str().ok()?.to_owned();
            let stat = statat(folder, name.as_str(), AtFlags::SYMLINK_NOFOLLOW).ok()?;
            generated(&name).then_some(((stat.st_mtime as i64, stat.st_mtime_nsec as i64), name))
        })
        .collect();
    logs.sort();
    let surplus = logs.len().saturating_sub(KEPT_LOGS);
    for (_, name) in logs.into_iter().take(surplus) {
        let _ = unlinkat(folder, name.as_str(), AtFlags::empty());
    }
}

impl fmt::Display for HostFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} failed{}", self.step, self.kind.phrase())?;
        if let Some(code) = self.exit {
            write!(f, ", exit {code}")?;
        }
        match &self.log {
            Log::Kept(name) => write!(f, "; raw output stays on this host as {name}"),
            Log::Empty => write!(f, "; it printed nothing"),
            Log::Unkept => write!(f, "; raw output could not be kept on this host"),
        }
    }
}

impl std::error::Error for HostFailure {}

#[cfg(test)]
pub(crate) fn kept_text(message: &str) -> String {
    let (_, name) = message
        .split_once("raw output stays on this host as ")
        .expect(message);
    let name = name.split_inclusive(".log").next().unwrap();
    std::fs::read_to_string(directory().join(name)).unwrap()
}

#[cfg(test)]
pub(crate) mod audit_tests;
#[cfg(test)]
mod tests;
