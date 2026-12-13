//! Admission and timing for full local verification.
use super::{Result, git, phase, verify_local};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

fn clean_tree() -> Option<String> {
    if git(&["status", "--porcelain"]).ok()?.is_empty() {
        git(&["rev-parse", "HEAD^{tree}"]).ok()
    } else {
        None
    }
}

fn record_duration(dir: &Path, tree: &str, millis: u128) -> Result {
    fs::create_dir_all(dir)?;
    let file = tempfile::NamedTempFile::new_in(dir)?;
    fs::write(file.path(), format!("{tree} {millis}"))?;
    file.persist(dir.join(&tree[..2]))?;
    Ok(())
}

pub fn run() -> Result {
    let tree = clean_tree();
    let common = PathBuf::from(git(&["rev-parse", "--git-common-dir"])?);
    let lock = fs::File::options()
        .create(true)
        .append(true)
        .open(common.join("ac-verify.lock"))?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(fs::TryLockError::WouldBlock) => {
            if tree.is_none() {
                return Err("Cannot queue without a clean Git tree. Run again when verification is free or the tree is clean.".into());
            }
            phase("Waiting for local verification", || Ok(lock.lock()?))?;
            if clean_tree() != tree {
                return Err("Working tree changed while waiting for verification".into());
            }
        }
        Err(fs::TryLockError::Error(error)) => return Err(error.into()),
    }

    let start = Instant::now();
    phase("Local verification", verify_local)?;
    let elapsed = start.elapsed().as_millis();
    if let Some(tree) = tree
        && clean_tree().as_ref() == Some(&tree)
        && let Err(error) = record_duration(&common.join("ac-verify"), &tree, elapsed)
    {
        eprintln!("Local verification timing unavailable: {error}");
    }
    Ok(())
}
