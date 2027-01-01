use super::{Result, settings_write};
use std::{
    collections::BTreeMap,
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use time::format_description::well_known::Rfc3339;

pub const HELP: &str = "usage: ac workspace upgrade STORE SETTINGS_FILE ASSETS_DIR REVISION [ENDPOINT]

upgrade installs the running executable and ASSETS_DIR as release REVISION for the workspace in
STORE. For an Overlord-enabled install, ENDPOINT (or AC_UPGRADE_ENDPOINT) is the
current commander-facing board endpoint. After services and the revision are
verified, upgrade runs the same terminal contract and real temporary-window
smoke as `ac workspace terminal-check`/`terminal-smoke`; failure leaves the
upgrade pending and removes no old release or backup. It stops the active agent-company-* user units, copies everything in STORE that a build can
rewrite to backups/TIME-before-REVISION, points runtime/current and both ASSETS and AC_ASSETS in SETTINGS_FILE at
the release, starts the same units and waits up to thirty seconds for them, or AC_UPGRADE_WAIT_SECONDS.
Where `ac worker install-pi` has installed Pi files, it also refreshes them; a refusal is printed and never fails
the install.
It then takes the median of five full workspace snapshot times, alternates the previous and current executables over the
same read several times, and appends the confirmation with `{rev, at, ms, build?, local_ms?, ci?}`
to `evidence/perf-series.jsonl` (30 days, 500 lines, flock). An absent or failed comparison cannot
open work and never fails the install. The private diagnostics stay out of public history.
It then removes every release except this one and the one it replaced, and every such
backup except the three newest.
Write-once evidence (including the state-build series), append-only source containers, releases and earlier backups are not copied.
A failed backup copy names its path. A rerun of a release that is already current keeps, as the previous release, the
one its earlier attempt replaced, as that attempt's backup records. If a unit
does not come back, it reports the backup and the previous release, removes nothing and fails.
A state-build measurement failure is printed and never fails the install.
The disposable `ac workspace look` capture excludes evidence, so its photographs show `unknown` for the state-build line;
the live board (`ac workspace look ENDPOINT KEY` and the page) reads the series from the production store.
Run it with the newly built executable; `./install.sh` builds and runs it.";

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

fn copy(from: &Path, to: &Path) -> Result<()> {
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

fn back_up(from: &Path, to: &Path) -> Result<()> {
    copy(from, to).map_err(|error| format!("Backup of {} failed: {error}", from.display()).into())
}

fn replaced(store: &Path, revision: &str, release: &Path) -> Result<Option<PathBuf>> {
    let suffix = format!("-before-{}", &revision[..12]);
    Ok(entries(&store.join("backups"))?
        .into_iter()
        .rev()
        .filter(|backup| named(backup).ends_with(&suffix))
        .find_map(|backup| {
            let text = fs::read_to_string(backup.join("previous-release")).ok()?;
            let path = PathBuf::from(text.trim());
            (!text.trim().is_empty() && path != release).then_some(path)
        }))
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

fn claim_pending(runtime: &Path, revision: &str) -> Result<bool> {
    fs::create_dir_all(runtime)?;
    let pending = runtime.join("upgrade-pending");
    let external =
        std::env::var_os("AC_UPGRADE_MARKER_EXTERNAL").is_some_and(|value| !value.is_empty());
    if pending.try_exists()? && fs::metadata(&pending)?.is_file() {
        let marker = fs::read_to_string(&pending)?;
        let (_, current) = marker
            .trim_end()
            .split_once(' ')
            .ok_or("Invalid pending upgrade marker")?;
        if current != revision {
            return Err(format!(
                "Another upgrade is pending for {current}; finish it before upgrading to {revision}"
            )
            .into());
        }
        return Ok(!external);
    }
    if pending.try_exists()? {
        return Ok(false);
    }
    if external {
        return Err("The install's pending upgrade marker is missing".into());
    }
    let at = time::OffsetDateTime::now_utc().format(&Rfc3339)?;
    let temporary = runtime.join("upgrade-pending.new");
    fs::write(&temporary, format!("{at} {revision}\n"))?;
    fs::rename(temporary, pending)?;
    Ok(true)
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
    let (store, settings, assets, revision, endpoint) = match args {
        [store, settings, assets, revision] => (*store, *settings, *assets, *revision, None),
        [store, settings, assets, revision, endpoint] => {
            (*store, *settings, *assets, *revision, Some(*endpoint))
        }
        _ => return Err(HELP.into()),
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
    let mut units: Vec<String> = String::from_utf8(listed.stdout)?
        .lines()
        .filter_map(|line| line.split_whitespace().next().map(str::to_string))
        .collect();
    let required = runtime.join("upgrade-units");
    if required.try_exists()? {
        for unit in serde_json::from_slice::<Vec<String>>(&fs::read(&required)?)? {
            if !unit.starts_with("agent-company-") {
                return Err("Invalid pending workspace unit".into());
            }
            if !units.contains(&unit) {
                units.push(unit);
            }
        }
    }
    if !units
        .iter()
        .any(|name| name == "agent-company-workspace.service")
    {
        return Err("No active or pending agent-company-workspace.service. Restore the controller before upgrading".into());
    }
    let owns_pending = claim_pending(&runtime, revision)?;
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
        if let Some(source) = super::worker::machines::binary_overlord_source() {
            fs::write(staging.join("overlord-source"), format!("{source}\n"))?;
        }
        fs::rename(&staging, &release)?;
    }
    if fs::read_to_string(release.join("revision"))?.trim() != revision {
        return Err("Staged workspace revision differs from the upgrade target".into());
    }
    let mut previous = fs::read_link(runtime.join("current")).ok();
    if previous.as_deref() == Some(release.as_path()) {
        previous = replaced(store, revision, &release)?;
    }
    let saved = tempfile::NamedTempFile::new_in(&runtime)?;
    serde_json::to_writer(saved.as_file(), &units)?;
    saved.as_file().sync_all()?;
    saved.persist(&required)?;
    let all = |verb: &str| -> Result<bool> {
        let mut args = vec![verb];
        args.extend(units.iter().map(String::as_str));
        Ok(systemctl(&args)?.status.success())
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
            back_up(&entry, &backup.join("store").join(named(&entry)))?;
        }
    }
    let before = previous.as_deref().map(Path::to_string_lossy);
    fs::write(
        backup.join("previous-release"),
        format!("{}\n", before.as_deref().unwrap_or("")),
    )?;
    fs::copy(settings, backup.join("workspace.env"))?;
    if let Some(path) = path_ac
        && !path.starts_with(releases.canonicalize()?)
    {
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
    fs::write(&rewritten, &text)?;
    fs::rename(&rewritten, settings)?;
    let link = runtime.join("current.new");
    let _ = fs::remove_file(&link);
    std::os::unix::fs::symlink(&release, &link)?;
    fs::rename(&link, runtime.join("current"))?;
    fs::write(
        store.join("reply-hook-installed"),
        b"reply hook installed\n",
    )?;
    // Mark this install attempt unmeasured before the new build serves, so the
    // first live request cannot show the previous result as current.
    if let Err(error) = super::perf::mark_pending(store, revision) {
        eprintln!("perf pending skipped: {error}");
    }
    if !all("start")? {
        return Err("The user units could not be started; a restart will be retried".into());
    }
    restart.0.clear();
    super::worker::pi_setup::refresh();
    // A reporter that starts before the controller listens exits and is restarted by its unit,
    // so each unit gets that one cycle before it is judged.
    let wait = std::env::var("AC_UPGRADE_WAIT_SECONDS")
        .ok()
        .and_then(|seconds| seconds.parse::<u64>().ok())
        .unwrap_or(30);
    let mut down = Vec::new();
    for _ in 0..=wait / 2 {
        down.clone_from(&units);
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
    if fs::read_to_string(runtime.join("current/revision"))?.trim() != revision {
        return Err("Current workspace revision differs from the upgrade target".into());
    }
    let settings_text = fs::read_to_string(settings)?;
    let overlord_config = std::env::var_os("AC_OVERLORD_CONFIG")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
                .join(".config/overlord/hosts.env")
        });
    let overlord_text = match fs::read_to_string(&overlord_config) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(_) => {
            return Err("Overlord hosts.env: could not be read".into());
        }
    };
    if super::terminal_contract::terminals_enabled(&settings_text, &overlord_text) {
        let endpoint = endpoint
            .map(str::to_owned)
            .or_else(|| std::env::var("AC_UPGRADE_ENDPOINT").ok())
            .filter(|endpoint| !endpoint.is_empty())
            .ok_or(
                "This Overlord-enabled upgrade needs the current ENDPOINT as its fifth argument or AC_UPGRADE_ENDPOINT",
            )?;
        super::terminal_contract::enforce(&endpoint, settings, &overlord_config)?;
        super::terminal_contract::smoke_gate(&endpoint, settings, &overlord_config)?;
    }
    // One installed state-build measurement per successful install, before GC.
    let origin =
        super::settings::environment_value(&text, "AC_PERF_ORIGIN").filter(|id| !id.is_empty());
    let previous_ac = previous.as_ref().map(|release| release.join("ac"));
    super::perf::timing::measure_and_append(
        store,
        revision,
        origin.as_deref(),
        previous_ac.as_deref(),
    );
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
    fs::remove_file(required)?;
    if owns_pending {
        fs::remove_file(runtime.join("upgrade-pending"))?;
    }
    println!("Backup at {}.", backup.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_backup_entry_that_vanishes_after_the_listing_names_its_path() {
        let temp = tempfile::tempdir().unwrap();
        let backup = temp.path().join("backup");
        fs::create_dir_all(&backup).unwrap();
        let journal = temp.path().join("store/worker-resume.sqlite-journal");
        let bare = copy(&journal, &backup.join(named(&journal))).unwrap_err();
        assert_eq!(bare.to_string(), "No such file or directory (os error 2)");
        let error = back_up(&journal, &backup.join(named(&journal))).unwrap_err();
        assert_eq!(
            error.to_string(),
            format!(
                "Backup of {} failed: No such file or directory (os error 2)",
                journal.display()
            )
        );
    }
}
