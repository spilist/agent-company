use super::generated;
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

const IDLE: Duration = Duration::from_secs(24 * 60 * 60);
const CACHES: [&str; 4] = ["deps", "incremental", ".fingerprint", "build"];
const LOCKS: [&str; 3] = [".cargo-lock", ".cargo-build-lock", ".cargo-artifact-lock"];

fn busy() -> Option<Vec<PathBuf>> {
    fs::read_link("/proc/self/cwd").ok()?;
    let processes = fs::read_dir("/proc").ok()?.flatten();
    Some(
        processes
            .flat_map(|process| ["cwd", "exe"].map(|link| fs::read_link(process.path().join(link))))
            .flatten()
            .collect(),
    )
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
        || busy().is_none_or(|paths| {
            paths
                .iter()
                .any(|path| path.starts_with(profile) || path.starts_with(checkout))
        })
    {
        return false;
    }
    let mut removed = true;
    for path in present() {
        removed &= fs::remove_dir_all(path).is_ok();
    }
    removed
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
        if keep.iter().any(|kept| profile.starts_with(kept)) {
            continue;
        }
        if remove(&profile, &checkout, since) {
            removed += 1;
            let _ = fs::remove_file(record.path());
        }
    }
    removed
}
