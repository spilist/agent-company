use crate::workspace::{Result, duty, perf, push, repositories, store::standing, types::Condition};
use rusqlite::Connection;
use std::path::Path;

pub(super) struct Observation {
    pub conditions: Vec<Condition>,
    pub occurrences: duty::Count,
    pub performance: (perf::Perf, Option<perf::Installed>),
    pub devices: Option<push::devices::ReadonlyState>,
    pub repositories: repositories::Observed,
}

impl Observation {
    pub(super) fn read(tx: &Connection, root: &Path) -> Result<Self> {
        Ok(Self {
            conditions: standing(tx, root)?,
            occurrences: duty::count(tx)?,
            performance: perf::projection(root),
            devices: push::devices::readonly_state(root),
            repositories: repositories::Observed::read(tx)?,
        })
    }
}
