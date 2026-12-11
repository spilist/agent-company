use super::{Result, settings_write};
use std::{
    collections::BTreeMap,
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub const HELP: &str = "usage: ac workspace upgrade STORE SETTINGS_FILE ASSETS_DIR REVISION

upgrade installs the running executable and ASSETS_DIR as release REVISION for the workspace in
STORE, and sync the registered overlord Muse extension at REVISION from the AC_REPOSITORY checkout
(best effort: a skipped sync still installs the release, and the check lines that follow name any
remaining drift). It stops the active agent-company-* user units, copies everything in STORE that a build can
rewrite to backups/TIME-before-REVISION, points runtime/current and both ASSETS and AC_ASSETS in SETTINGS_FILE at
the release, starts the same units and waits up to thirty seconds for them, or AC_UPGRADE_WAIT_SECONDS. It then removes every
release except this one and the one it replaced, and every such backup except the three newest.
Write-once evidence, append-only source containers, releases and earlier backups are not copied. If a unit
does not come back, it reports the backup and the previous release, removes nothing and fails.
Run it with the newly built executable; `make upgrade` builds and runs it.";

/// What an upgrade never copies: write-once or append-only content, releases and earlier backups.
const UNCOPIED: [&str; 4] = ["backups", "runtime", "evidence", "sources"];
const BACKUPS: usize = 3;

fn systemctl(args: &[&str]) -> Result<std::process::Output> {
    let program = std::env::var("AC_SYSTEMCTL").unwrap_or_else(|_| "systemctl".into());
    Ok(Command::new(program).arg("--user").args(args).output()?)
}

struct RestartOnDrop(Vec<String>);
impl Drop for RestartOnDrop {
    fn drop(&mut self) {
        if !self.0.is_empty() {
            let mut args = vec!["start"];
            args.extend(self.0.iter().map(String::as_str));
            let _ = systemctl(&args);
        }
    }
}

pub(super) fn copy(from: &Path, to: &Path) -> Result<()> {
    let kind = fs::symlink_metadata(from)?.file_type();
    if kind.is_symlink() {
        std::os::unix::fs::symlink(fs::read_link(from)?, to)?;
    } else if kind.is_dir() {
        fs::create_dir(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            copy(&entry.path(), &to.join(entry.file_name()))?;
        }
    } else if kind.is_file() {
        fs::copy(from, to)?;
    }
    Ok(())
}

fn entries(directory: &Path) -> Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    if directory.is_dir() {
        for entry in fs::read_dir(directory)? {
            found.push(entry?.path());
        }
    }
    found.sort();
    Ok(found)
}

fn named(path: &Path) -> &str {
    path.file_name().and_then(|n| n.to_str()).unwrap_or("")
}

fn path_ac() -> Result<Option<PathBuf>> {
    for directory in std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()) {
        let path = directory.join("ac");
        if fs::metadata(&path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0) {
            let parent = path.parent().ok_or("PATH ac has no parent")?;
            return Ok(Some(fs::canonicalize(parent)?.join("ac")));
        }
    }
    Ok(None)
}

fn install_path_ac(path: &Path, source: &Path, backup: &Path) -> Result<()> {
    fs::copy(path, backup.join("path-ac"))?;
    fs::write(
        backup.join("path-ac-location"),
        format!("{}\n", path.display()),
    )?;
    let mut file = tempfile::NamedTempFile::new_in(path.parent().ok_or("PATH ac has no parent")?)?;
    std::io::copy(&mut fs::File::open(source)?, &mut file)?;
    file.as_file()
        .set_permissions(fs::metadata(source)?.permissions())?;
    file.as_file().sync_all()?;
    file.persist(path).map_err(|e| e.error)?;
    Ok(())
}

pub fn run(args: &[&str]) -> Result<()> {
    let [store, settings, assets, revision] = args else {
        return Err(HELP.into());
    };
    let (store, settings, assets) = (Path::new(store), Path::new(settings), Path::new(assets));
    if revision.len() < 12 || !revision.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(
            "REVISION is a commit identity of at least twelve hexadecimal characters".into(),
        );
    }
    if !store.join("journal.sqlite3").is_file() || !settings.is_file() {
        return Err("STORE has no journal or SETTINGS_FILE is missing".into());
    }
    if !assets.join("index.html").is_file() {
        return Err("Build the workspace assets before upgrading".into());
    }
    let path_ac = path_ac()?;
    let runtime = store.join("runtime");
    let releases = runtime.join("releases");
    let release = releases.join(revision);
    if !release.join("ac").is_file() {
        let staging = releases.join(format!(".staging-{}", std::process::id()));
        if staging.exists() {
            fs::remove_dir_all(&staging)?;
        }
        fs::create_dir_all(&staging)?;
        fs::copy(std::env::current_exe()?, staging.join("ac"))?;
        copy(assets, &staging.join("workspace"))?;
        fs::write(staging.join("revision"), format!("{revision}\n"))?;
        fs::rename(&staging, &release)?;
    }
    let previous = fs::read_link(runtime.join("current")).ok();
    let listed = systemctl(&[
        "list-units",
        "--plain",
        "--no-legend",
        "--state=active",
        "agent-company-*",
    ])?;
    if !listed.status.success() {
        return Err("The user units could not be listed".into());
    }
    let units: Vec<String> = String::from_utf8_lossy(&listed.stdout)
        .lines()
        .filter_map(|line| line.split_whitespace().next().map(str::to_string))
        .collect();
    let all = |verb: &str| -> Result<bool> {
        let mut args = vec![verb];
        args.extend(units.iter().map(String::as_str));
        Ok(units.is_empty() || systemctl(&args)?.status.success())
    };
    let mut restart = RestartOnDrop(units.clone());
    if !all("stop")? {
        return Err("The running units could not all be stopped; restarting them".into());
    }
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let backup = store
        .join("backups")
        .join(format!("{seconds:010}-before-{}", &revision[..12]));
    fs::create_dir_all(backup.join("store"))?;
    for entry in entries(store)? {
        if !UNCOPIED.contains(&named(&entry)) {
            copy(&entry, &backup.join("store").join(named(&entry)))?;
        }
    }
    let before = previous.as_deref().map(Path::to_string_lossy);
    fs::write(
        backup.join("previous-release"),
        format!("{}\n", before.as_deref().unwrap_or("")),
    )?;
    fs::copy(settings, backup.join("workspace.env"))?;
    if let Some(path) = path_ac {
        install_path_ac(&path, &release.join("ac"), &backup)?;
    }
    let assets_dir = release.join("workspace").display().to_string();
    let updates: BTreeMap<String, String> = [
        ("ASSETS".to_owned(), assets_dir.clone()),
        ("AC_ASSETS".to_owned(), assets_dir),
    ]
    .into_iter()
    .collect();
    let text = settings_write::merged_text(
        &fs::read_to_string(settings)?,
        &["ASSETS", "AC_ASSETS"],
        &updates,
    );
    let rewritten = settings.with_extension("env.new");
    fs::write(&rewritten, text)?;
    fs::rename(&rewritten, settings)?;
    let link = runtime.join("current.new");
    let _ = fs::remove_file(&link);
    std::os::unix::fs::symlink(&release, &link)?;
    fs::rename(&link, runtime.join("current"))?;
    fs::write(
        store.join("reply-hook-installed"),
        b"reply hook installed\n",
    )?;
    let settings_text = fs::read_to_string(settings).unwrap_or_default();
    let (mut lines, mut verdict) = super::extension::sync_for_upgrade(&settings_text, revision);
    let owed = verdict["reload_needed"].as_bool() == Some(true);
    if !owed
        && fs::read(store.join("extension-sync.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
            .is_some_and(|old| {
                old["revision"].as_str() == Some(revision)
                    && old["reload_needed"].as_bool() == Some(true)
            })
    {
        lines.push(
            "Reload extensions so the new manifest runs: `POST /api/ext/reload` or restart overlord, then verify `/api/capabilities` lists `muse`."
                .to_owned(),
        );
        verdict["reload_needed"] = serde_json::json!(true);
    }
    for line in &lines {
        println!("{line}");
    }
    let verdict_result = tempfile::NamedTempFile::new_in(store).and_then(|mut tmp| {
        std::io::Write::write_all(
            &mut tmp,
            serde_json::to_string(&verdict)
                .unwrap_or_default()
                .as_bytes(),
        )?;
        tmp.as_file().sync_all()?;
        tmp.persist(store.join("extension-sync.json"))
            .map_err(|error| error.error)
            .map(|_| ())
    });
    match verdict_result {
        Ok(()) => {}
        Err(error) => println!("SKIPPED extension verdict: {error}."),
    }
    if !all("start")? {
        return Err("The user units could not be started; a restart will be retried".into());
    }
    restart.0.clear();
    // A reporter that starts before the controller listens exits and is restarted by its unit,
    // so each unit gets that one cycle before it is judged.
    let wait = std::env::var("AC_UPGRADE_WAIT_SECONDS")
        .ok()
        .and_then(|seconds| seconds.parse::<u64>().ok())
        .unwrap_or(30);
    let mut down = units.clone();
    for _ in 0..=wait / 2 {
        down.retain(|unit| {
            !systemctl(&["is-active", "--quiet", unit]).is_ok_and(|o| o.status.success())
        });
        if down.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    if !down.is_empty() {
        return Err(format!(
            "Not running after the upgrade: {}. The backup is {} and the previous release is {}; nothing was removed.",
            down.join(" "),
            backup.display(),
            before.as_deref().unwrap_or("unknown")
        )
        .into());
    }
    for old in entries(&releases)? {
        if old != release && Some(old.as_path()) != previous.as_deref() {
            fs::remove_dir_all(old)?;
        }
    }
    let made: Vec<PathBuf> = entries(&store.join("backups"))?
        .into_iter()
        .filter(|path| {
            let name = named(path);
            path.is_dir()
                && name.len() > 18
                && name[..10].bytes().all(|b| b.is_ascii_digit())
                && name[10..].starts_with("-before-")
        })
        .collect();
    for old in made.iter().rev().skip(BACKUPS) {
        fs::remove_dir_all(old)?;
    }
    println!("Installed {revision}; backup at {}.", backup.display());
    Ok(())
}
