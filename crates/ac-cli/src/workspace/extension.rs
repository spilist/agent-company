use super::{Result, settings};
use std::{
    collections::BTreeMap,
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};

const FILES: [&str; 2] = ["extension.json", "observe.py"];
type Inventory = BTreeMap<String, (Vec<u8>, bool)>;
type Outcome<T> = std::result::Result<T, String>;
type Gate<T> = std::result::Result<T, Option<String>>;
type Synced = (Vec<String>, serde_json::Value);

enum Reg {
    Yes,
    No,
    Corrupt(String),
}

fn setting(all: &BTreeMap<String, String>, key: &str) -> Option<String> {
    all.get(key)
        .filter(|v| !v.trim().is_empty())
        .map(|v| v.trim().to_owned())
}

fn valid_rev(rev: &str) -> bool {
    rev.len() >= 12 && rev.bytes().all(|b| b.is_ascii_hexdigit())
}

fn rev_from_store(store: &Path) -> std::result::Result<String, String> {
    let current = store.join("runtime").join("current");
    let shown = current.display().to_string();
    let target = fs::read_link(&current)
        .map_err(|_| format!("{shown} does not point at an installed release"))?;
    let name = target
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or(format!("{} does not name a release", current.display()))?;
    if !valid_rev(name) {
        return Err(format!(
            "installed release {name:?} is not a revision identity"
        ));
    }
    Ok(name.to_owned())
}

fn git(repo: &Path, args: &[&str]) -> std::result::Result<Vec<u8>, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .map_err(|error| format!("git failed: {error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        let shown = stderr.chars().take(300).collect::<String>();
        return Err(format!("git {} failed: {}", args[0], shown));
    }
    Ok(output.stdout)
}

fn inventory(repo: &Path, rev: &str) -> std::result::Result<Inventory, String> {
    if !valid_rev(rev) {
        return Err(format!("revision {rev:?} is not a revision identity"));
    }
    let full = String::from_utf8_lossy(&git(
        repo,
        &["rev-parse", "--verify", &format!("{rev}^{{commit}}")],
    )?)
    .trim()
    .to_owned();
    let mut out: Inventory = BTreeMap::new();
    for file in FILES {
        let bytes = git(repo, &["show", &format!("{full}:extensions/muse/{file}")])?;
        let tree = git(
            repo,
            &["ls-tree", &full, "--", &format!("extensions/muse/{file}")],
        )?;
        let tree = String::from_utf8_lossy(&tree).into_owned();
        let mode = tree
            .split_whitespace()
            .next()
            .ok_or(format!("{file} is missing at {full}"))?;
        if mode != "100644" && mode != "100755" {
            return Err(format!(
                "{file} at {full} is a {mode} entry and cannot be synced"
            ));
        }
        out.insert(file.to_owned(), (bytes, mode == "100755"));
    }
    Ok(out)
}

struct Premise(PathBuf, PathBuf, String, Inventory);

fn problems_for(premise: &Premise, path: &Path) -> Vec<String> {
    let path = path.display().to_string();
    let repo = premise.1.join("extensions/muse").display().to_string();
    let rev = premise.2.clone();
    let mut problems = Vec::new();
    for file in FILES {
        let (want, _) = premise.3.get(file).expect("inventory holds both files");
        let installed = premise
            .0
            .join("extensions/muse")
            .join(file)
            .display()
            .to_string();
        match fs::read(installed.as_str()) {
            Err(_) => problems.push(format!(
                "MISMATCH extensions/muse in {path}: installed {installed} is missing at {rev}. Fix: run `make upgrade`.{}",
                reload_tail(file)
            )),
            Ok(actual) if actual != *want => problems.push(format!(
                "MISMATCH extensions/muse in {path}: installed {file} differs from {repo} at {rev} (installed at {installed}). Fix: run `make upgrade`.{}",
                reload_tail(file)
            )),
            Ok(_) => {}
        }
    }
    problems
}

fn reload_tail(file: &str) -> String {
    if file == "extension.json" {
        " The manifest is held until a reload, so after `make upgrade` reload extensions (`POST /api/ext/reload` or restart overlord) and verify `/api/capabilities` lists `muse`."
    } else {
        " It takes effect on the next poll without a reload."
    }
    .to_owned()
}

// One premise for both callers. Err(None) is the quiet case (unregistered).
fn env_nonempty(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|v| !v.is_empty())
}

fn gate(all: &BTreeMap<String, String>, rev: impl FnOnce() -> Outcome<String>) -> Gate<Premise> {
    let root = env_nonempty("OVERLORD_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(|| env_nonempty("HOME").map(|home| PathBuf::from(home).join(".config/overlord")));
    let root = root.ok_or_else(|| {
        Some("OVERLORD_CONFIG_DIR and HOME are unset. Fix: set one and rerun".to_owned())
    })?;
    let registry = root.join("extensions.json");
    let registered = match fs::read(&registry) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Reg::No,
        Err(_) => Reg::Corrupt(format!("{} cannot be read", registry.display())),
        Ok(bytes) => match serde_json::from_slice::<serde_json::Value>(&bytes) {
            Ok(value)
                if value
                    .pointer("/extensions/muse/enabled")
                    .and_then(|v| v.as_bool())
                    == Some(true) =>
            {
                Reg::Yes
            }
            Ok(_) => Reg::No,
            Err(_) => Reg::Corrupt(format!("{} is not valid JSON", registry.display())),
        },
    };
    match registered {
        Reg::No => return Err(None),
        Reg::Corrupt(what) => {
            return Err(Some(format!(
                "overlord registration {what}. Fix: repair {}",
                registry.display()
            )));
        }
        Reg::Yes => {}
    }
    let Some(repository) = setting(all, "AC_REPOSITORY") else {
        return Err(Some(
            "AC_REPOSITORY is not set, so the installed extension cannot be compared with the checkout. Fix: set AC_REPOSITORY to a checkout"
                .to_owned(),
        ));
    };
    if !Path::new(&repository).is_absolute() {
        return Err(Some(format!(
            "AC_REPOSITORY={repository:?} is not an absolute path. Fix: set AC_REPOSITORY to the checkout path"
        )));
    }
    let rev = rev().map_err(Some)?;
    let inv = inventory(Path::new(&repository), &rev).map_err(|error| {
        Some(format!(
            "{error}. Fix: install git, set AC_REPOSITORY to a checkout containing {rev}, and run `make upgrade`"
        ))
    })?;
    Ok(Premise(root, PathBuf::from(&repository), rev, inv))
}

pub(super) fn check_problems(all: &BTreeMap<String, String>, path: &Path) -> Vec<String> {
    let path = path.display().to_string();
    match gate(all, || {
        let Some(store) = setting(all, "STORE") else {
            return Err("STORE is not set, so the installed revision cannot be read. Fix: run `ac workspace init` and run `make upgrade`".to_owned());
        };
        rev_from_store(&PathBuf::from(&store))
    }) {
        Err(None) => Vec::new(),
        Err(Some(detail)) => vec![format!("UNVERIFIED extensions/muse in {path}: {detail}.")],
        Ok(premise) => {
            let mut problems = problems_for(&premise, Path::new(&path));
            if problems.is_empty() && reload_needed(all, &premise.2) {
                problems.push(format!(
                    "UNVERIFIED extensions/muse in {path}: a reload is still owed at {}. Fix: reload extensions (`POST /api/ext/reload` or restart overlord) and verify `/api/capabilities` lists `muse`.",
                    premise.2
                ));
            }
            problems
        }
    }
}

fn reload_needed(all: &BTreeMap<String, String>, rev: &str) -> bool {
    let Some(store) = setting(all, "STORE") else {
        return false;
    };
    std::fs::read(PathBuf::from(&store).join("extension-sync.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .is_some_and(|value| {
            value["revision"].as_str() == Some(rev)
                && value["reload_needed"].as_bool() == Some(true)
        })
}

fn refuse_symlinks(root: &Path) -> Result<()> {
    for tail in ["", "extensions", "extensions/muse"] {
        let path = root.join(tail);
        if fs::symlink_metadata(&path).is_ok_and(|meta| meta.file_type().is_symlink()) {
            let path = path.display().to_string();
            return Err(format!("{path} is a symlink; remove it, then run `make upgrade`").into());
        }
    }
    Ok(())
}

fn differs(inv: &Inventory, installed: &Path, file: &str) -> bool {
    inv.get(file).is_some_and(|(want, _)| {
        fs::read(installed.join(file))
            .ok()
            .is_none_or(|actual| actual != *want)
    })
}

fn sync(root: &Path, inv: &Inventory) -> Result<(bool, bool)> {
    let installed = root.join("extensions").join("muse");
    refuse_symlinks(root)?;
    fs::create_dir_all(&installed)?;
    let diff: Vec<&str> = FILES
        .iter()
        .copied()
        .filter(|file| differs(inv, &installed, file))
        .collect();
    if diff.is_empty() {
        return Ok((false, false));
    }
    let mut temps = Vec::new();
    for file in diff {
        let (want, exec) = inv.get(file).cloned().unwrap();
        let mut temp = tempfile::NamedTempFile::new_in(&installed)?;
        std::io::Write::write_all(&mut temp, &want)?;
        temp.as_file()
            .set_permissions(fs::Permissions::from_mode(if exec { 0o755 } else { 0o644 }))?;
        temp.as_file().sync_all()?;
        temps.push((file, temp));
    }
    let mut changed_json = false;
    let mut changed_observe = false;
    for (file, temp) in temps {
        temp.persist(installed.join(file))
            .map_err(|error| error.error)?;
        if file == "extension.json" {
            changed_json = true;
        } else {
            changed_observe = true;
        }
    }
    Ok((changed_json, changed_observe))
}

fn done(revision: &str, result: &str, lines: Vec<String>, reload_needed: bool) -> Synced {
    let verdict = serde_json::json!({"revision": revision, "result": result, "lines": lines, "reload_needed": reload_needed});
    (lines.clone(), verdict)
}

pub(super) fn sync_for_upgrade(settings_text: &str, revision: &str) -> Synced {
    let all = settings::parse(settings_text);
    match gate(&all, || Ok(revision.to_owned())) {
        Err(None) => done(
            revision,
            "unregistered",
            vec![
                "SKIPPED extensions/muse sync: `muse` is not registered on this machine, so no extension directory was created. Install it with `overlord ext add /path/to/agent-company/extensions/muse` first when needed."
                    .to_owned(),
            ],
            false,
        ),
        Err(Some(detail)) => done(
            revision,
            "skipped",
            vec![format!("SKIPPED extensions/muse sync: {detail}.")],
            false,
        ),
        Ok(premise) => {
            let installed = premise.0.join("extensions/muse");
            match sync(&premise.0, &premise.3) {
                Err(error) => done(
                    revision,
                    "failed",
                    vec![format!("SKIPPED extensions/muse sync: {error}.")],
                    false,
                ),
                Ok((changed_json, changed_observe)) => {
                    let mut lines = Vec::new();
                    let from = premise.1.join("extensions/muse").display().to_string();
                    let to = installed.display().to_string();
                    if !changed_json && !changed_observe {
                        lines.push(format!(
                            "Synced extensions/muse from {from} at {revision}: already in sync."
                        ));
                        done(revision, "synced", lines, false)
                    } else {
                        lines.push(format!(
                            "Synced extensions/muse from {from} at {revision} to {to}."
                        ));
                        if changed_json {
                            lines.push("Reload extensions so the new manifest runs: `POST /api/ext/reload` or restart overlord, then verify `/api/capabilities` lists `muse`.".to_owned());
                        } else {
                            lines.push(
                                "`observe.py` takes effect on the next poll without a reload."
                                    .to_owned(),
                            );
                        }
                        done(revision, "changed", lines, changed_json)
                    }
                }
            }
        }
    }
}
