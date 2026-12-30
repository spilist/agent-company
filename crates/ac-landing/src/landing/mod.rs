mod absence;
mod arrival;
mod block;
pub mod board;
pub mod checkout;
pub mod checks;
mod evidence;
mod external;
pub mod external_pulls;
mod fields;
pub(crate) mod generated;
mod github;
mod github_publish;
pub mod handoff;
pub mod installer;
mod lanes;
pub mod manual;
pub mod notice;
pub mod queue;
mod repair;
mod rerun;
pub mod retire;
pub mod screens;
mod serial;
mod stale;
mod step;
pub mod supervisor;
#[cfg(test)]
mod tests;

use crate::{
    Result,
    commands::{Opening, Settled},
    journal::oid,
};
use ac_agents::file_lock::FileLock;
use ac_agents::runner::{
    self, bounded, bounded_diagnostic_for, bounded_for, bounded_nested, bounded_nested_limit,
};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::{fs::OpenOptions, path::Path};

/// The controller must obtain these from the currently delivered report, never from HEAD or prose.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Work {
    pub task: String,
    pub report: String,
    pub commit: String,
}

#[derive(Clone, Copy)]
pub struct Application<'a> {
    pub root: &'a Path,
    pub execute: for<'r> fn(&Connection, &Path, Opening<'r>) -> Result<Settled<'r>>,
    pub stage: screens::Stage,
}

fn lock_file(store: &Path) -> Result<std::fs::File> {
    Ok(OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(store.join("landing.lock"))?)
}

fn lock(store: &Path) -> Result<FileLock> {
    Ok(FileLock::attempt(lock_file(store)?)
        .map_err(|_| "another landing pass holds the store lock")?)
}

#[test]
fn every_translated_rule_matches_its_lean_definition_on_every_sample() {
    crate::test_lean::compare("landing", &[("landing", generated::rule)]);
}
