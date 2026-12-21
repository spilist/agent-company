use serde::Serialize;
use std::{
    fmt,
    io::Write,
    path::{Path, PathBuf},
};

const KEPT_LOGS: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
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

    fn phrase(self) -> &'static str {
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
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/state")
        })
        .join("agent-company/host-output")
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
            save(dir, &[heading.as_bytes(), raw].concat()).map_or(Log::Unkept, Log::Kept)
        };
        Self {
            step,
            kind: Kind::of(&String::from_utf8_lossy(raw)),
            exit,
            log,
        }
    }
}

fn private(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    crate::storage::create_directory(dir)?;
    let meta = std::fs::symlink_metadata(dir)?;
    let owner = rustix::process::getuid().as_raw();
    if !meta.is_dir() || meta.uid() != owner || meta.permissions().mode() & 0o077 != 0 {
        return Err(std::io::Error::other(
            "host output directory is not private",
        ));
    }
    Ok(())
}

fn save(dir: &Path, raw: &[u8]) -> std::io::Result<String> {
    private(dir)?;
    let mut file = tempfile::Builder::new()
        .prefix("host-output-")
        .suffix(".log")
        .tempfile_in(dir)?;
    file.write_all(raw)?;
    file.as_file().sync_all()?;
    let (_, path) = file.keep().map_err(|error| error.error)?;
    prune(dir);
    path.file_name()
        .and_then(|name| name.to_str())
        .map(str::to_owned)
        .ok_or_else(|| std::io::Error::other("host log name"))
}

fn prune(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut logs: Vec<_> = entries
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("host-output-")
        })
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .collect();
    logs.sort();
    let surplus = logs.len().saturating_sub(KEPT_LOGS);
    for (_, path) in logs.into_iter().take(surplus) {
        let _ = std::fs::remove_file(path);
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
mod tests;
