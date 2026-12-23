//! The ac queue is off unless configured and requires a single main writer.
mod absence;
mod arrival;
mod block;
mod bounded;
pub(super) mod checks;
mod evidence;
pub mod external;
pub mod generated;
pub(crate) mod github;
mod github_publish;
mod handoff;
pub mod installer;
pub(super) mod manual;
pub(super) mod notice;
pub mod repair;
mod rerun;
pub(super) mod retire;
pub(super) mod screens;
pub(super) mod serial;
pub(crate) mod share;
mod stale;
pub(super) mod step;
pub mod supervisor;
#[cfg(test)]
mod tests;
#[cfg(not(target_os = "linux"))]
pub(in crate::workspace) use bounded::stop_child_now;
pub(in crate::workspace) use bounded::{BoundedTail, key_text, stop_child, stop_owned_group};
pub(crate) use bounded::{
    bounded, bounded_diagnostic_for, bounded_for, bounded_nested, bounded_nested_limit,
};

use super::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{fs::OpenOptions, path::Path};

/// The controller must obtain these from the currently delivered report, never from HEAD or prose.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Work {
    pub task: String,
    pub report: String,
    pub commit: String,
}

pub(crate) fn oid(s: &str) -> bool {
    matches!(s.len(), 40 | 64)
        && s.bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

pub(crate) fn queue_blocked(check: &Value) -> bool {
    block::parked(check)
}

struct LandingLock(std::fs::File);

impl Drop for LandingLock {
    fn drop(&mut self) {
        // A concurrent fork can retain the open file description until exec.
        // End this pass's lock even while that duplicate remains open.
        let _ = self.0.unlock();
    }
}

fn lock_file(store: &Path) -> Result<std::fs::File> {
    Ok(OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(store.join("landing.lock"))?)
}

fn lock(store: &Path) -> Result<LandingLock> {
    let lock = lock_file(store)?;
    lock.try_lock()
        .map_err(|_| "another landing pass holds the store lock")?;
    Ok(LandingLock(lock))
}
