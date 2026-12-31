use crate::worker_process::{self, Result};
use std::{
    env, fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Component, Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

const PACKAGE: &str = "@earendil-works/pi-coding-agent";
const DEFAULT_LIMIT: u64 = 1024 * 1024 * 1024;

pub struct Update {
    pub action: &'static str,
    pub before: String,
    pub after: String,
}

fn home() -> Result<PathBuf> {
    env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| "HOME must be absolute".to_string())
}

pub fn root() -> Result<PathBuf> {
    if let Some(value) = env::var_os("AC_PERSONAL_PI_RELEASES") {
        let path = PathBuf::from(value);
        return path
            .is_absolute()
            .then_some(path)
            .ok_or_else(|| "AC_PERSONAL_PI_RELEASES must be absolute".to_string());
    }
    Ok(home()?.join(".local/share/agent-company/worker-tools/pi-releases"))
}

fn limit_bytes() -> Result<u64> {
    let Some(value) = env::var_os("AC_PERSONAL_PI_RELEASE_BYTES") else {
        return Ok(DEFAULT_LIMIT);
    };
    value
        .to_str()
        .and_then(|text| text.parse::<u64>().ok())
        .filter(|limit| *limit > 0)
        .ok_or_else(|| "AC_PERSONAL_PI_RELEASE_BYTES must be a positive whole number".to_string())
}

fn package_dir(executable: &Path) -> Result<PathBuf> {
    let mut dir = executable
        .parent()
        .ok_or_else(|| "personal Pi has no parent".to_string())?
        .to_path_buf();
    loop {
        let manifest = dir.join("package.json");
        if let Ok(bytes) = fs::read(&manifest)
            && serde_json::from_slice::<serde_json::Value>(&bytes)
                .ok()
                .and_then(|value| value["name"].as_str().map(|name| name == PACKAGE))
                .unwrap_or(false)
        {
            return Ok(dir);
        }
        if !dir.pop() {
            return Err("personal Pi package directory not found".to_string());
        }
    }
}

fn package_bin(package: &Path) -> Result<PathBuf> {
    let bytes = fs::read(package.join("package.json"))
        .map_err(|_| "personal Pi package.json unreadable".to_string())?;
    let value: serde_json::Value = serde_json::from_slice(&bytes)
        .map_err(|_| "personal Pi package.json invalid".to_string())?;
    let text = value["bin"]["pi"].as_str().unwrap_or("dist/bundle/cli.js");
    let relative = Path::new(text);
    if relative.is_absolute()
        || relative
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
    {
        return Err("personal Pi bin path is not relative".to_string());
    }
    Ok(relative.to_path_buf())
}

pub fn package_root(executable: &Path) -> Option<PathBuf> {
    let real = fs::canonicalize(executable).ok()?;
    package_dir(&real).ok()
}

pub fn check_layout(personal: &Path) -> std::result::Result<(), &'static str> {
    let real = fs::canonicalize(personal).map_err(|_| "personal Pi cannot be resolved")?;
    let package = package_dir(&real).map_err(|_| "personal Pi package directory not found")?;
    package_bin(&package).map_err(|_| "personal Pi bin path invalid")?;
    Ok(())
}

fn copy_tree(source: &Path, destination: &Path) -> Result<()> {
    let metadata = fs::symlink_metadata(source)
        .map_err(|e| format!("cannot read {}: {e}", source.display()))?;
    if metadata.file_type().is_symlink() {
        let target = fs::read_link(source).map_err(|e| e.to_string())?;
        symlink(&target, destination).map_err(|e| e.to_string())?;
        return Ok(());
    }
    if metadata.is_dir() {
        fs::create_dir_all(destination).map_err(|e| e.to_string())?;
        for entry in fs::read_dir(source).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            copy_tree(&entry.path(), &destination.join(entry.file_name()))?;
        }
        return Ok(());
    }
    fs::copy(source, destination).map_err(|e| e.to_string())?;
    fs::set_permissions(destination, metadata.permissions()).map_err(|e| e.to_string())?;
    Ok(())
}

fn dir_size(path: &Path) -> Result<u64> {
    let metadata = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if metadata.file_type().is_symlink() {
        return Ok(0);
    }
    if metadata.is_dir() {
        let mut total = 0u64;
        for entry in fs::read_dir(path).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            total = total
                .checked_add(dir_size(&entry.path())?)
                .ok_or_else(|| "release size overflow".to_string())?;
        }
        return Ok(total);
    }
    Ok(metadata.len())
}

fn published(root: &Path) -> Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.to_string()),
    };
    let mut releases = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        let path = entry.path();
        if fs::symlink_metadata(&path)
            .map(|m| m.is_dir())
            .unwrap_or(false)
        {
            releases.push(path);
        }
    }
    Ok(releases)
}

fn clean_version(version: &str) -> String {
    version
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn unclear(before: String) -> Update {
    Update {
        action: "deferred-unclear",
        before: before.clone(),
        after: before,
    }
}

fn staging(personal: &Path, worker: &Path, root: &Path, limit: u64) -> Result<Update> {
    let before = worker_process::version(personal)?;
    if check_layout(personal).is_err() {
        return Ok(unclear(before));
    }
    let real = match fs::canonicalize(personal) {
        Ok(path) => path,
        Err(_) => return Ok(unclear(before)),
    };
    let package = match package_dir(&real) {
        Ok(path) => path,
        Err(_) => return Ok(unclear(before)),
    };
    let bin = match package_bin(&package) {
        Ok(path) => path,
        Err(_) => return Ok(unclear(before)),
    };
    let _ = cleanup_at(personal, root)?;
    let retained = published(root)?.iter().try_fold(0u64, |total, release| {
        total
            .checked_add(dir_size(release)?)
            .ok_or_else(|| "release size overflow".to_string())
    })?;
    if retained >= limit || retained.saturating_add(dir_size(&package)?) > limit {
        return Ok(Update {
            action: "deferred-full",
            before: before.clone(),
            after: before,
        });
    }
    fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let staging = tempfile::Builder::new()
        .prefix(".staging-")
        .tempdir_in(root)
        .map_err(|e| e.to_string())?;
    fs::set_permissions(staging.path(), fs::Permissions::from_mode(0o700))
        .map_err(|e| e.to_string())?;
    let staged_package = staging.path().join("lib/node_modules").join(PACKAGE);
    if let Some(parent) = staged_package.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    copy_tree(&package, &staged_package)?;
    let staged_bin_dir = staging.path().join("bin");
    fs::create_dir_all(&staged_bin_dir).map_err(|e| e.to_string())?;
    let staged_bin = staged_bin_dir.join("pi");
    let target = Path::new("../lib/node_modules").join(PACKAGE).join(&bin);
    symlink(&target, &staged_bin).map_err(|e| e.to_string())?;
    let config = tempfile::Builder::new()
        .prefix(".pi-update-config-")
        .tempdir_in(root)
        .map_err(|e| e.to_string())?;
    fs::set_permissions(config.path(), fs::Permissions::from_mode(0o700))
        .map_err(|e| e.to_string())?;
    let paths = env::var_os("PATH").ok_or_else(|| "missing PATH".to_string())?;
    let path = env::join_paths(
        env::split_paths(&paths).filter(|dir| Some(dir.as_path()) != worker.parent()),
    )
    .map_err(|_| "invalid PATH".to_string())?;
    let mut command = Command::new(&staged_bin);
    for key in [
        "PI_SELF_UPDATE_COMMAND",
        "PI_PACKAGE_DIR",
        "AC_WORKER_PI",
        "AC_PERSONAL_PI",
        "NODE_OPTIONS",
        "PI_HARDWARE_CURSOR",
        "AC_PI_MODEL",
        "AC_WORKER_CONCURRENCY_PI",
        "AC_PI_CREDENTIAL_SOCKET",
        "AC_OVERLORD",
        "AC_STORE",
        "AC_WORKER_AGENTS",
        "AC_WORKER_PROFILE_PI",
        "AC_WORKER_PROFILE_CODEX",
        "AC_WORKER_PROFILE_CLAUDE",
        "AC_WORKER_PROFILE_AGY",
        "CODEX_HOME",
        "CLAUDE_CONFIG_DIR",
        "OPENGATEWAY_API_KEY",
    ] {
        command.env_remove(key);
    }
    command
        .args(["update", "--self", "--no-approve"])
        .env("PI_CODING_AGENT_DIR", config.path())
        .env("PATH", path);
    worker_process::output(&mut command).map_err(|_| "CLI update failed".to_string())?;
    let after = worker_process::version(&staged_bin)?;
    if after == before {
        return Ok(Update {
            action: "up-to-date",
            before,
            after,
        });
    }
    let mut retained = 0u64;
    for release in published(root)? {
        retained = retained
            .checked_add(dir_size(&release)?)
            .ok_or_else(|| "release size overflow".to_string())?;
    }
    let config_size = dir_size(config.path())?;
    let total = retained
        .checked_add(dir_size(staging.path())?)
        .and_then(|size| size.checked_add(config_size))
        .ok_or_else(|| "release size overflow".to_string())?;
    if total > limit {
        return Ok(Update {
            action: "deferred-full",
            before: before.clone(),
            after: before,
        });
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut name = format!("{}-{stamp}-{}", clean_version(&after), std::process::id());
    let mut release = root.join(&name);
    let mut suffix = 0u32;
    while release.exists() {
        suffix += 1;
        name = format!(
            "{}-{stamp}-{}-{suffix}",
            clean_version(&after),
            std::process::id()
        );
        release = root.join(&name);
    }
    let staged_path = staging.keep();
    if let Err(error) = fs::rename(&staged_path, &release) {
        let _ = fs::remove_dir_all(&staged_path);
        return Err(error.to_string());
    }
    let link_name = personal
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("pi");
    let parent = personal
        .parent()
        .ok_or_else(|| "personal Pi has no parent".to_string())?;
    let temporary = parent.join(format!(
        ".{link_name}.ac-pi-release-{}-{}",
        std::process::id(),
        suffix
    ));
    let _ = fs::remove_file(&temporary);
    symlink(release.join("bin/pi"), &temporary).map_err(|e| e.to_string())?;
    if let Err(error) = fs::rename(&temporary, personal) {
        let _ = fs::remove_file(&temporary);
        return Err(error.to_string());
    }
    Ok(Update {
        action: "updated",
        before,
        after,
    })
}

pub fn update(personal: &Path, worker: &Path) -> Result<Update> {
    staging(personal, worker, &root()?, limit_bytes()?)
}

pub fn cleanup(personal: &Path) -> Result<Vec<PathBuf>> {
    cleanup_at(personal, &root()?)
}

fn current_release(personal: &Path) -> Option<PathBuf> {
    let target = fs::read_link(personal).ok()?;
    let target = if target.is_absolute() {
        target
    } else {
        personal.parent()?.join(target)
    };
    let release = target.parent()?.parent()?.to_path_buf();
    fs::canonicalize(&release).ok().or(Some(release))
}

fn managed_release(release: &Path) -> bool {
    let bin = release.join("bin/pi");
    let package = release
        .join("lib/node_modules")
        .join(PACKAGE)
        .join("package.json");
    fs::symlink_metadata(bin).is_ok() && fs::metadata(package).is_ok_and(|meta| meta.is_file())
}

fn cleanup_at(personal: &Path, root: &Path) -> Result<Vec<PathBuf>> {
    let current = current_release(personal);
    let mut releases = published(root)?;
    releases.sort_by_key(|path| {
        fs::metadata(path)
            .and_then(|m| m.modified())
            .ok()
            .unwrap_or(UNIX_EPOCH)
    });
    releases.reverse();
    let mut kept = 0usize;
    let mut removed = Vec::new();
    for release in releases {
        if !managed_release(&release) {
            continue;
        }
        let canonical = fs::canonicalize(&release).unwrap_or_else(|_| release.clone());
        if current
            .as_ref()
            .is_some_and(|current| *current == canonical)
        {
            continue;
        }
        if kept < 2 {
            kept += 1;
            continue;
        }
        fs::remove_dir_all(&release).map_err(|e| e.to_string())?;
        removed.push(release);
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleanup_keeps_current_and_two_previous_releases() {
        let temp = tempfile::tempdir().unwrap();
        let personal = temp.path().join("personal/bin/pi");
        let root = temp.path().join("releases");
        fs::create_dir_all(personal.parent().unwrap()).unwrap();
        fs::create_dir_all(&root).unwrap();
        let mut last = None;
        for index in 0..4 {
            let release = root.join(format!("1.{index}.0"));
            fs::create_dir_all(release.join("bin")).unwrap();
            fs::write(release.join("bin/pi"), b"").unwrap();
            let package = release.join("lib/node_modules").join(PACKAGE);
            fs::create_dir_all(&package).unwrap();
            fs::write(package.join("package.json"), b"{}").unwrap();
            let _ = fs::remove_file(&personal);
            symlink(release.join("bin/pi"), &personal).unwrap();
            last = Some(release);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let unrelated = root.join("unrelated");
        fs::create_dir_all(&unrelated).unwrap();
        fs::write(unrelated.join("keep.txt"), b"keep").unwrap();
        fs::create_dir_all(last.unwrap().join("bin")).unwrap();
        let removed = cleanup_at(&personal, &root).unwrap();
        assert_eq!(removed.len(), 1);
        assert_eq!(published(&root).unwrap().len(), 4);
        assert!(unrelated.join("keep.txt").is_file());
    }
}
