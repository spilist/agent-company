use super::generated;
use std::{
    env, fs,
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, SystemTime},
};

const IDLE: Duration = Duration::from_secs(24 * 60 * 60);
const CACHES: [&str; 4] = ["deps", "incremental", ".fingerprint", "build"];
const LOCKS: [&str; 3] = [".cargo-lock", ".cargo-build-lock", ".cargo-artifact-lock"];

fn busy(checkout: &Path) -> Option<Vec<PathBuf>> {
    if cfg!(target_os = "macos") {
        return listed_by_lsof(checkout);
    }
    fs::read_link("/proc/self/cwd").ok()?;
    let processes = fs::read_dir("/proc").ok()?.flatten();
    Some(
        processes
            .flat_map(|process| ["cwd", "exe"].map(|link| fs::read_link(process.path().join(link))))
            .flatten()
            .collect(),
    )
}

/// macOS has no `/proc`. Anything that may be a partial read gives `None`.
fn listed_by_lsof(checkout: &Path) -> Option<Vec<PathBuf>> {
    // `unescaped` cannot recover these from lsof's notation.
    let mut bytes = checkout.as_os_str().as_bytes().iter();
    if bytes.any(|byte| *byte == b'\\' || byte.is_ascii_control()) {
        return None;
    }
    let output = Command::new("/usr/sbin/lsof")
        .env("LC_ALL", "C")
        .args(["-nP", "-d", "cwd,txt", "-F", "n"])
        .output()
        .ok()?;
    if !output.status.success() || !output.stderr.is_empty() {
        return None;
    }
    let paths = output
        .stdout
        .split(|byte| *byte == b'\n')
        .filter_map(|line| line.strip_prefix(b"n"))
        .map(unescaped)
        .collect::<Option<Vec<_>>>()?;
    let own = [
        env::current_dir().ok()?,
        env::current_exe().ok()?.canonicalize().ok()?,
    ];
    own.iter().all(|path| paths.contains(path)).then_some(paths)
}

/// A name that is not a path is lsof's account of what it could not read.
fn unescaped(mut name: &[u8]) -> Option<PathBuf> {
    if !name.starts_with(b"/") {
        return None;
    }
    let mut bytes = Vec::new();
    while let Some((&first, rest)) = name.split_first() {
        let code = name
            .strip_prefix(br"\x")
            .and_then(|hex| std::str::from_utf8(hex.get(..2)?).ok())
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        bytes.push(code.unwrap_or(first));
        name = if code.is_some() { &name[4..] } else { rest };
    }
    Some(std::ffi::OsString::from_vec(bytes).into())
}

fn changed_since(path: &Path, since: SystemTime) -> bool {
    let Ok((kind, modified)) =
        fs::symlink_metadata(path).and_then(|data| Ok((data.file_type(), data.modified()?)))
    else {
        return true;
    };
    modified > since
        || kind.is_dir()
            && fs::read_dir(path).map_or(true, |mut entries| {
                entries.any(|entry| entry.map_or(true, |e| changed_since(&e.path(), since)))
            })
}

fn ours(profile: &Path) -> bool {
    ["build", ".fingerprint"].iter().any(|directory| {
        fs::read_dir(profile.join(directory)).is_ok_and(|entries| {
            entries.flatten().any(|entry| {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                name == "ac-cli" || name.starts_with("ac-cli-")
            })
        })
    })
}

fn remove(profile: &Path, checkout: &Path, since: SystemTime) -> bool {
    if !ours(profile) || !profile.join(LOCKS[0]).is_file() {
        return false;
    }
    let mut locks = Vec::new();
    for name in LOCKS {
        match fs::File::open(profile.join(name)) {
            Ok(file) if file.try_lock().is_ok() => locks.push(file),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            _ => return false,
        }
    }
    let caches = CACHES.map(|name| profile.join(name));
    let present = || caches.iter().filter(|path| path.symlink_metadata().is_ok());
    if present().any(|path| changed_since(path, since))
        || busy(checkout).is_none_or(|paths| paths.iter().any(|path| path.starts_with(checkout)))
    {
        return false;
    }
    present().all(|path| fs::remove_dir_all(path).is_ok())
}

pub(super) fn reclaim(repository: &Path, root: &Path, shared_directory: &Path) -> usize {
    if !repository.join("crates/ac-cli/build.rs").is_file() {
        return 0;
    }
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return 0;
    };
    let Some(since) = SystemTime::now().checked_sub(IDLE) else {
        return 0;
    };
    let Ok(records) = fs::read_dir(home.join(".cache/agent-company/builds")) else {
        return 0;
    };
    let primary = shared_directory
        .parent()
        .filter(|_| shared_directory.ends_with(".git"));
    let usual = home.join(".cache/agent-company/slots");
    let trees = [root, &usual].into_iter().flat_map(|slots| {
        (1..=generated::maximum_slots()).map(|n| slots.join(n.to_string()).join("tree"))
    });
    let keep: Vec<_> = primary
        .map(Path::to_owned)
        .into_iter()
        .chain(trees)
        .filter_map(|path| path.canonicalize().ok())
        .collect();
    let mut removed = 0;
    for record in records.flatten() {
        let Ok(text) = fs::read_to_string(record.path()) else {
            continue;
        };
        let mut lines = text.lines().map(PathBuf::from);
        let (Some(profile), Some(checkout)) = (lines.next(), lines.next()) else {
            continue;
        };
        let profile = match profile.canonicalize() {
            Ok(profile) => profile,
            Err(error) => {
                if error.kind() == std::io::ErrorKind::NotFound {
                    let _ = fs::remove_file(record.path());
                }
                continue;
            }
        };
        let checkout = checkout.canonicalize().unwrap_or(checkout);
        if !profile.starts_with(&checkout) || keep.iter().any(|kept| profile.starts_with(kept)) {
            continue;
        }
        if remove(&profile, &checkout, since) {
            removed += 1;
            let _ = fs::remove_file(record.path());
        }
    }
    removed
}
