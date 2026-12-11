//! The installed muse extension matches the installed revision.
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};

const FILES: [&str; 2] = ["extension.json", "observe.py"];
const RELOAD_LINE: &str = "Muse extension.json changed: the daemon still holds the old manifest; reload it (POST /api/ext/reload or restart the daemon) and verify /api/capabilities lists muse.";

fn config_root() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("OVERLORD_CONFIG_DIR").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(|home| PathBuf::from(home).join(".config/overlord"))
}

fn registered(root: &Path) -> Result<bool, String> {
    let path = root.join("extensions.json");
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };
    let value: serde_json::Value = serde_json::from_slice(&bytes)
        .map_err(|e| format!("{} is not JSON: {e}", path.display()))?;
    Ok(value
        .pointer("/extensions/muse/enabled")
        .and_then(|e| e.as_bool())
        .unwrap_or(false))
}

fn git_text(repo: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn full_rev(repo: &Path, rev: &str) -> Option<String> {
    let full = git_text(
        repo,
        &["rev-parse", "--verify", &format!("{rev}^{{commit}}")],
    )?;
    let full = full.trim();
    (full.len() >= 40 && full.bytes().all(|b| b.is_ascii_hexdigit())).then(|| full.to_owned())
}

fn blob(repo: &Path, full: &str, file: &str) -> Option<Vec<u8>> {
    let path = format!("extensions/muse/{file}");
    let entry = git_text(repo, &["ls-tree", full, &path])?;
    let mode = entry.split_whitespace().next()?;
    if mode != "100644" && mode != "100755" {
        return None;
    }
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["show", &format!("{full}:{path}")])
        .output()
        .ok()?;
    out.status.success().then_some(out.stdout)
}

fn refused(root: &Path) -> bool {
    let dir = root.join("extensions/muse");
    let mut paths = vec![root.to_owned(), root.join("extensions"), dir.clone()];
    for file in FILES {
        paths.push(dir.join(file));
    }
    paths
        .iter()
        .any(|p| fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink()))
}

fn skipped(reason: String) -> String {
    format!(
        "SKIPPED muse extension sync: {reason}; the core upgrade is installed. Fix: run `ac workspace init --check`."
    )
}

fn write_file(dir: &Path, target: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    let mode = if target.exists() {
        fs::metadata(target)?.permissions()
    } else {
        fs::Permissions::from_mode(0o644)
    };
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    temp.as_file().set_permissions(mode)?;
    temp.persist(target).map_err(|e| e.error)?;
    Ok(())
}

pub(super) fn sync(repo: Option<&Path>, revision: &str) -> Vec<String> {
    let Some(root) = config_root() else {
        return vec![skipped(
            "no overlord config directory (OVERLORD_CONFIG_DIR or HOME)".to_owned(),
        )];
    };
    match registered(&root) {
        Ok(true) => {}
        Ok(false) => return vec![],
        Err(reason) => return vec![skipped(reason)],
    }
    let Some(repo) = repo else {
        return vec![skipped(
            "not run from a checkout, so the installed revision cannot be read".to_owned(),
        )];
    };
    if refused(&root) {
        return vec![skipped(
            "the installed extension path goes through a symlink".to_owned(),
        )];
    }
    let Some(full) = full_rev(repo, revision) else {
        return vec![skipped(format!(
            "revision {revision} does not resolve in {}",
            repo.display()
        ))];
    };
    let mut blobs = Vec::new();
    for file in FILES {
        let Some(blob) = blob(repo, &full, file) else {
            return vec![skipped(format!(
                "{} lacks extensions/muse/{file} at {full}",
                repo.display()
            ))];
        };
        blobs.push(blob);
    }
    let dir = root.join("extensions/muse");
    if let Err(e) = fs::create_dir_all(&dir) {
        return vec![skipped(format!("cannot create {}: {e}", dir.display()))];
    }
    let mut lines = Vec::new();
    let mut manifest = false;
    for (file, bytes) in FILES.iter().zip(&blobs) {
        let target = dir.join(file);
        if fs::read(&target).ok().as_deref() == Some(bytes.as_slice()) {
            continue;
        }
        match write_file(&dir, &target, bytes) {
            Ok(()) if *file == "extension.json" => manifest = true,
            Ok(()) => {}
            Err(e) => lines.push(skipped(format!("cannot write {}: {e}", target.display()))),
        }
    }
    if manifest {
        lines.push(RELOAD_LINE.to_owned());
    }
    lines
}

fn current_rev(store: &Path) -> Option<String> {
    let current = store.join("runtime/current");
    if fs::metadata(&current).is_err() {
        return None;
    }
    let rev = fs::read_link(&current)
        .ok()?
        .file_name()?
        .to_str()?
        .to_owned();
    (rev.len() >= 12 && rev.bytes().all(|b| b.is_ascii_hexdigit())).then_some(rev)
}

pub(super) fn check_problems(file: &Path, settings: &BTreeMap<String, String>) -> Vec<String> {
    let unverified = |reason: &str| -> Vec<String> {
        vec![format!(
            "UNVERIFIED muse extension in {}: {reason}. Fix: run `make upgrade` from the checkout.",
            file.display()
        )]
    };
    let Some(store) = settings.get("STORE").filter(|s| !s.is_empty()) else {
        return vec![];
    };
    if !Path::new(store).join("journal.sqlite3").is_file() {
        return vec![];
    }
    let Some(root) = config_root() else {
        return unverified("no overlord config directory (OVERLORD_CONFIG_DIR or HOME)");
    };
    match registered(&root) {
        Ok(true) => {}
        Ok(false) => return vec![],
        Err(reason) => return unverified(&reason),
    }
    if refused(&root) {
        return unverified("the installed extension path goes through a symlink");
    }
    let Some(rev) = current_rev(Path::new(store)) else {
        return unverified("STORE/runtime/current does not name an existing release");
    };
    let Some(repo) = settings
        .get("AC_REPOSITORY")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    else {
        return unverified(
            "AC_REPOSITORY is missing or not absolute; set it to the persistent checkout",
        );
    };
    let Some(full) = full_rev(&repo, &rev) else {
        return unverified(&format!(
            "revision {rev} does not resolve in {}",
            repo.display()
        ));
    };
    let dir = root.join("extensions/muse");
    let mut problems = Vec::new();
    for name in FILES {
        let Some(blob) = blob(&repo, &full, name) else {
            return unverified(&format!(
                "{} lacks extensions/muse/{name} at {full}",
                repo.display()
            ));
        };
        if fs::read(dir.join(name)).ok().as_deref() != Some(blob.as_slice()) {
            problems.push(format!(
                "MISMATCH muse extension in {}: {} differs from the installed revision. Fix: run `make upgrade`.",
                file.display(),
                dir.join(name).display()
            ));
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_enabled_muse_entry_counts_as_registered() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(registered(dir.path()), Ok(false));
        fs::write(dir.path().join("extensions.json"), "{[broken").unwrap();
        assert!(registered(dir.path()).is_err());
        fs::write(dir.path().join("extensions.json"), "{\"extensions\":{}}").unwrap();
        assert_eq!(registered(dir.path()), Ok(false));
        fs::write(
            dir.path().join("extensions.json"),
            "{\"extensions\":{\"muse\":{\"enabled\":false}}}",
        )
        .unwrap();
        assert_eq!(registered(dir.path()), Ok(false));
        fs::write(
            dir.path().join("extensions.json"),
            "{\"extensions\":{\"muse\":{\"enabled\":true}}}",
        )
        .unwrap();
        assert_eq!(registered(dir.path()), Ok(true));
    }

    #[test]
    fn symlinks_are_refused_and_a_dangling_current_is_unverified() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("overlord");
        fs::create_dir_all(root.join("extensions/muse")).unwrap();
        assert!(!refused(&root));
        fs::remove_dir_all(root.join("extensions")).unwrap();
        std::os::unix::fs::symlink(dir.path(), root.join("extensions")).unwrap();
        assert!(refused(&root));
        let store = dir.path().join("store");
        fs::create_dir_all(store.join("runtime")).unwrap();
        assert_eq!(current_rev(&store), None);
        std::os::unix::fs::symlink(
            store.join("runtime/releases/0123456789abcdef"),
            store.join("runtime/current"),
        )
        .unwrap();
        assert_eq!(current_rev(&store), None);
        fs::create_dir_all(store.join("runtime/releases/0123456789abcdef")).unwrap();
        assert_eq!(current_rev(&store).as_deref(), Some("0123456789abcdef"));
    }
}
