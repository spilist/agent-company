use super::{Result, clean_tree};
use std::{fs, path::Path, time::Instant};

pub(super) fn record_duration(dir: &Path, tree: &str, millis: u128) -> Result {
    fs::create_dir_all(dir)?;
    let file = tempfile::NamedTempFile::new_in(dir)?;
    fs::write(file.path(), format!("{tree} {millis}"))?;
    file.persist(dir.join(&tree[..2]))?;
    Ok(())
}

#[allow(dead_code)]
pub(super) struct Single {
    _file: fs::File,
}

#[allow(dead_code)]
impl Single {
    pub(super) fn acquire() -> Result<(Self, f64)> {
        let dir = std::env::temp_dir().join("agent-company-verify");
        fs::create_dir_all(&dir)?;
        let file = fs::File::options()
            .create(true)
            .append(true)
            .open(dir.join("machine.lock"))?;
        let start = Instant::now();
        file.lock()?;
        Ok((Self { _file: file }, start.elapsed().as_secs_f64()))
    }
}

pub(super) fn record_marker(
    tree: &Option<String>,
    slot: bool,
    elapsed: u128,
    before: Option<super::reuse::Before>,
    scope: &str,
) -> Result {
    if let Some(tree) = tree
        && clean_tree().as_ref() == Some(tree)
        && let Err(error) = super::reuse::record(tree, slot, elapsed, before, scope)
    {
        eprintln!("Local verification reuse marker unavailable: {error}");
    }
    Ok(())
}

pub(super) fn documents_pass(tree: &Option<String>, slot: bool, files: &[String]) -> Result {
    let start = Instant::now();
    let before = tree
        .as_ref()
        .and_then(|_| super::reuse::before(slot, super::docscope::DOCS_SCOPE));
    super::docscope::verify_docs_only()?;
    if let Some(tree) = tree
        && clean_tree().as_ref() != Some(tree)
    {
        return Err("Working tree changed during verification".into());
    }
    let elapsed = start.elapsed().as_millis();
    record_marker(tree, slot, elapsed, before, super::docscope::DOCS_SCOPE)?;
    eprintln!(
        "Passed {} for {} ({} changed files); tree {}",
        super::docscope::DOCS_SCOPE,
        files.join(", "),
        files.len(),
        tree.as_deref().unwrap_or("dirty")
    );
    Ok(())
}

static VERIFY_LEASE_FD: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);

pub(super) fn set_lease_fd(fd: i32) {
    VERIFY_LEASE_FD.store(fd, std::sync::atomic::Ordering::Relaxed);
}

pub(super) fn lease_fd() -> i32 {
    VERIFY_LEASE_FD.load(std::sync::atomic::Ordering::Relaxed)
}
