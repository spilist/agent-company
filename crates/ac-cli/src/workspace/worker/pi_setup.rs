use super::Result;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};

const MANIFEST: &str = ".ac-pi-manifest.json";
const LOCK: &str = ".ac-pi-install.lock";
static TEMP: AtomicU64 = AtomicU64::new(0);
const FILES: &[(&str, &str)] = &[
    (
        "models.json",
        include_str!("../../../assets/pi/models.json"),
    ),
    (
        "extensions/subagent/agents.ts",
        include_str!("../../../assets/pi/extensions/subagent/agents.txt"),
    ),
    (
        "extensions/subagent/index.ts",
        include_str!("../../../assets/pi/extensions/subagent/index.txt"),
    ),
    (
        "extensions/ac-policy.ts",
        include_str!("../../../assets/pi/extensions/ac-policy.txt"),
    ),
    (
        "extensions/ac-credential.mjs",
        include_str!("../../../assets/pi/extensions/ac-credential.txt"),
    ),
    (
        "extensions/ac-overlord-request-preview.ts",
        include_str!("../../../../../vendor/overlord/assets/pi-request-preview.ts"),
    ),
    (
        "agents/scout.md",
        include_str!("../../../assets/pi/agents/scout.txt"),
    ),
    (
        "agents/planner.md",
        include_str!("../../../assets/pi/agents/planner.txt"),
    ),
    (
        "agents/reviewer.md",
        include_str!("../../../assets/pi/agents/reviewer.txt"),
    ),
    (
        "agents/worker.md",
        include_str!("../../../assets/pi/agents/worker.txt"),
    ),
];

const LEGACY: &[(&str, &str)] = &[
    (
        "models.json",
        "1393132f2852733bf42d209edabd03158a68946502036a50a1cdc5ff11d35be4",
    ),
    (
        "extensions/subagent/index.ts",
        "530aeb84f0d5de60716c50b267bbe53a3b28824fab9534964f339b19b74ecfa0",
    ),
    (
        "extensions/subagent/agents.ts",
        "cc85ecd33b89aa575bea3d2a9a9da7654a6305da4de02e5041aa5342a1de29b4",
    ),
    (
        "agents/scout.md",
        "36070d67a870ee051b32fe35db4d4ed173b86c2c0204a54d74e283979626215e",
    ),
    (
        "agents/planner.md",
        "d9f97d6812dbfa9a8c2d11ee5d988cb9af33fe2c06d548dc3d2ad92bbbb4fb66",
    ),
    (
        "agents/reviewer.md",
        "bcf9d560205f33eebc69f5d4d32dd9bbf0bdcf7e3ed39b601db43558e1af7515",
    ),
    (
        "agents/worker.md",
        "e7c6ae3565c8fb9984791d54b57406cfa686fcd1a7e367e2d46d66b3ea0752df",
    ),
];

#[derive(Default, Deserialize, Serialize)]
struct Owned(BTreeMap<String, String>);

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn root() -> Result<PathBuf> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or("HOME must be an absolute path to install Pi")?;
    let root = std::env::var_os("PI_CODING_AGENT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".pi/agent"));
    if !root.is_absolute() {
        return Err("PI_CODING_AGENT_DIR must be an absolute path to install Pi".into());
    }
    Ok(root)
}

fn temporary(path: &Path, bytes: &[u8], sequence: &AtomicU64) -> Result<PathBuf> {
    let parent = path.parent().ok_or("Pi install target has no parent")?;
    fs::create_dir_all(parent)?;
    for _ in 0..100 {
        let id = sequence.fetch_add(1, Ordering::Relaxed);
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("file");
        let temp = parent.join(format!(".{name}.ac-pi-{}-{id}.tmp", std::process::id()));
        let mut file = match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
        {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        };
        let outcome = file
            .write_all(bytes)
            .and_then(|_| file.sync_all())
            .map_err(Into::into);
        if outcome.is_err() {
            let _ = fs::remove_file(&temp);
        }
        return outcome.map(|_| temp);
    }
    Err("could not allocate a private Pi install temporary file".into())
}

fn publish_new(temp: &Path, path: &Path) -> Result<()> {
    if let Err(error) = fs::hard_link(temp, path) {
        if error.kind() == std::io::ErrorKind::AlreadyExists {
            return Err(format!(
                "Refused to replace Pi file {} created during installation",
                path.display()
            )
            .into());
        }
        return Err(error.into());
    }
    fs::remove_file(temp)?;
    Ok(())
}

fn publish_replacement(temp: &Path, path: &Path, expected: &str) -> Result<()> {
    let parent = path.parent().ok_or("Pi install target has no parent")?;
    let directory = tempfile::Builder::new()
        .prefix(".ac-pi-displaced-")
        .tempdir_in(parent)?
        .keep();
    let displaced = directory.join("file");
    if let Err(error) = fs::rename(path, &displaced) {
        if error.kind() == std::io::ErrorKind::NotFound {
            return Err(format!(
                "Refused Pi file {} because it disappeared during installation",
                path.display()
            )
            .into());
        }
        return Err(error.into());
    }
    let actual = fs::read(&displaced).map(|bytes| digest(&bytes))?;
    if actual != expected {
        let restored = fs::hard_link(&displaced, path).is_ok();
        return Err(format!(
            "Refused Pi file {} because it changed during installation; the displaced file is preserved at {}{}",
            path.display(),
            displaced.display(),
            if restored { " and restored" } else { " because the destination was recreated" }
        )
        .into());
    }
    match fs::hard_link(temp, path) {
        Ok(()) => {
            fs::remove_file(temp)?;
            fs::remove_file(&displaced)?;
            fs::remove_dir(&directory)?;
            Ok(())
        }
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => Err(format!(
            "Refused Pi file {} because it was recreated during installation; the displaced file is preserved at {}",
            path.display(),
            displaced.display()
        )
        .into()),
        Err(error) => {
            let _ = fs::hard_link(&displaced, path);
            Err(error.into())
        }
    }
}

fn install_at(root: &Path) -> Result<BTreeMap<&'static str, &'static str>> {
    fs::create_dir_all(root)?;
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(root.join(LOCK))?;
    lock.lock()?;
    let manifest_path = root.join(MANIFEST);
    let (owned, manifest_expected): (Owned, Option<String>) = match fs::read(&manifest_path) {
        Ok(bytes) => (
            serde_json::from_slice(&bytes)
                .map_err(|_| "The ac Pi ownership manifest is not valid JSON")?,
            Some(digest(&bytes)),
        ),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => (Owned::default(), None),
        Err(error) => return Err(error.into()),
    };
    let mut pending: Vec<(
        &'static str,
        PathBuf,
        &'static str,
        &'static str,
        Option<String>,
    )> = Vec::new();
    for &(relative, text) in FILES {
        let path = root.join(relative);
        let wanted = digest(text.as_bytes());
        match fs::read(&path) {
            Ok(current) if digest(&current) == wanted => {}
            Ok(current) => {
                let current = digest(&current);
                let known_legacy = LEGACY
                    .iter()
                    .any(|(name, hash)| *name == relative && *hash == current);
                let unchanged_owned = owned.0.get(relative).is_some_and(|hash| *hash == current);
                if !unchanged_owned && !known_legacy {
                    return Err(format!(
                        "Refused modified Pi file {}; move it aside or restore the reviewed version before installing",
                        path.display()
                    )
                    .into());
                }
                pending.push((relative, path, text, "replaced", Some(current)));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                pending.push((relative, path, text, "installed", None));
            }
            Err(error) => return Err(error.into()),
        }
    }
    let mut changed = BTreeMap::new();
    for (relative, path, text, action, inspected) in pending {
        let current = match fs::read(&path) {
            Ok(bytes) => Some(digest(&bytes)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(error.into()),
        };
        if current != inspected {
            return Err(format!(
                "Refused Pi file {} because it changed during installation; retry after the edit finishes",
                path.display()
            )
            .into());
        }
        let temp = temporary(&path, text.as_bytes(), &TEMP)?;
        let outcome = match inspected {
            Some(expected) => publish_replacement(&temp, &path, &expected),
            None => publish_new(&temp, &path),
        };
        if outcome.is_err() {
            let _ = fs::remove_file(&temp);
        }
        outcome?;
        changed.insert(relative, action);
    }
    let manifest = Owned(
        FILES
            .iter()
            .map(|(relative, text)| ((*relative).into(), digest(text.as_bytes())))
            .collect(),
    );
    let bytes = (serde_json::to_string_pretty(&manifest)? + "\n").into_bytes();
    let temp = temporary(&manifest_path, &bytes, &TEMP)?;
    let outcome = match manifest_expected {
        Some(expected) => publish_replacement(&temp, &manifest_path, &expected),
        None => publish_new(&temp, &manifest_path),
    };
    if outcome.is_err() {
        let _ = fs::remove_file(&temp);
    }
    outcome?;
    Ok(changed)
}

pub(super) fn install() -> Result<serde_json::Value> {
    require_version(Path::new("pi"))?;
    let root = root()?;
    let changed = install_at(&root)?;
    Ok(serde_json::json!({
        "root": root,
        "version": "1.10.0",
        "changed": changed,
        "files": FILES.len(),
    }))
}

fn require_version(executable: &Path) -> Result<()> {
    let version = Command::new(executable)
        .arg("--version")
        .output()
        .map_err(|_| "Pi is not installed; install @earendil-works/pi-coding-agent 1.10.0 first")?;
    if !version.status.success() || String::from_utf8_lossy(&version.stdout).trim() != "1.10.0" {
        return Err("Pi 1.10.0 is required for the reviewed worker assets".into());
    }
    Ok(())
}

pub(super) fn verify(root: &Path, executable: &Path) -> Result<()> {
    require_version(executable)?;
    for &(relative, text) in FILES {
        let path = root.join(relative);
        let current = fs::read(&path).map_err(|_| {
            format!(
                "Managed Pi file {} is missing; run `ac worker install-pi`",
                path.display()
            )
        })?;
        if digest(&current) != digest(text.as_bytes()) {
            return Err(format!(
                "Managed Pi file {} does not match the reviewed version; run `ac worker install-pi`",
                path.display()
            )
            .into());
        }
    }
    Ok(())
}

pub(super) fn add_extensions(argv: &mut Vec<std::ffi::OsString>, root: &Path) {
    let prompt = argv.len().saturating_sub(1);
    for extension in [
        "extensions/subagent/index.ts",
        "extensions/ac-policy.ts",
        "extensions/ac-overlord-request-preview.ts",
    ] {
        argv.splice(
            prompt..prompt,
            ["--extension".into(), root.join(extension).into()],
        );
    }
}

pub(super) fn add_session_dir(argv: &mut Vec<std::ffi::OsString>, root: &Path) {
    let prompt = argv.len().saturating_sub(1);
    argv.splice(
        prompt..prompt,
        [
            "--session-dir".into(),
            root.join("sessions").into_os_string(),
        ],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeat_is_unchanged_and_local_drift_is_preserved() {
        let root = tempfile::tempdir().unwrap();
        let first = install_at(root.path()).unwrap();
        assert_eq!(first.len(), FILES.len());
        assert!(install_at(root.path()).unwrap().is_empty());
        let agents = root.path().join("extensions/subagent/agents.ts");
        fs::write(&agents, "my local change").unwrap();
        let error = install_at(root.path()).err().unwrap().to_string();
        assert!(error.contains("Refused modified Pi file"));
        assert_eq!(fs::read_to_string(&agents).unwrap(), "my local change");
    }

    #[test]
    fn foreign_file_is_preserved() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("agents")).unwrap();
        fs::write(root.path().join("agents/worker.md"), "mine").unwrap();
        let error = install_at(root.path()).err().unwrap().to_string();
        assert!(error.contains("Refused modified Pi file"));
        assert_eq!(
            fs::read_to_string(root.path().join("agents/worker.md")).unwrap(),
            "mine"
        );
        assert!(!root.path().join("models.json").exists());
        assert!(!root.path().join(MANIFEST).exists());
    }

    #[test]
    fn a_file_created_after_inspection_is_never_replaced() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join("asset");
        let temp = temporary(&target, b"reviewed", &TEMP).unwrap();
        fs::write(&target, "someone else's file").unwrap();
        assert!(publish_new(&temp, &target).is_err());
        assert_eq!(fs::read_to_string(&target).unwrap(), "someone else's file");
        fs::remove_file(temp).unwrap();
    }

    #[test]
    fn a_replacement_edit_after_inspection_is_restored() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join("asset");
        fs::write(&target, "reviewed old file").unwrap();
        let inspected = digest(b"reviewed old file");
        fs::write(&target, "editor saved this").unwrap();
        let temp = temporary(&target, b"reviewed new file", &TEMP).unwrap();

        let error = publish_replacement(&temp, &target, &inspected)
            .unwrap_err()
            .to_string();
        assert!(error.contains("changed during installation"));
        assert_eq!(fs::read_to_string(&target).unwrap(), "editor saved this");
        fs::remove_file(temp).unwrap();
    }

    #[test]
    fn concurrent_installers_serialize_publication() {
        let root = tempfile::tempdir().unwrap();
        let first = root.path().to_owned();
        let second = root.path().to_owned();
        let left = std::thread::spawn(move || install_at(&first).unwrap());
        let right = std::thread::spawn(move || install_at(&second).unwrap());
        let changed = left.join().unwrap().len() + right.join().unwrap().len();
        assert_eq!(changed, FILES.len());
    }

    #[test]
    fn pi_session_directory_is_before_the_prompt() {
        let root = tempfile::tempdir().unwrap();
        let mut argv: Vec<std::ffi::OsString> = ["pi", "prompt"].map(Into::into).to_vec();
        add_session_dir(&mut argv, root.path());
        assert_eq!(argv[1], "--session-dir");
        assert_eq!(argv[2], root.path().join("sessions"));
        assert_eq!(argv[3], "prompt");
    }

    #[cfg(unix)]
    #[test]
    fn verification_uses_the_bound_executable() {
        use std::os::unix::fs::PermissionsExt;

        let root = tempfile::tempdir().unwrap();
        install_at(root.path()).unwrap();
        let executable = root.path().join("bound-pi");
        let fixture = |version: &str| ["#!", "/bin/sh\nprintf '", version, "\\n'\n"].concat();
        fs::write(&executable, fixture("1.10.0")).unwrap();
        let mut permissions = fs::metadata(&executable).unwrap().permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&executable, permissions).unwrap();

        verify(root.path(), &executable).unwrap();
        fs::write(&executable, fixture("1.11.0")).unwrap();
        assert!(
            verify(root.path(), &executable)
                .unwrap_err()
                .to_string()
                .contains("1.10.0")
        );
        assert!(
            verify(root.path(), Path::new("/missing/pi"))
                .unwrap_err()
                .to_string()
                .contains("Pi is not installed")
        );
    }
}
