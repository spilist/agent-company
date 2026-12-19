//! The standing conditions of the board: readings reported by sessions, the pending upgrade, and
//! the controller's own rows.
use super::{Condition, Connection, Path, Result};
use crate::workspace::{readings, server::health, upgrade};

pub(super) fn standing(db: &Connection, root: &Path) -> Result<Vec<Condition>> {
    let mut conditions = readings::all(db)?;
    for rows in conditions.chunk_by_mut(|a, b| a.session == b.session) {
        let sequence = readings::report_sequence(db, &rows[0].session)?;
        for row in rows {
            row.report_sequence = sequence;
        }
    }
    conditions.extend(upgrade::pending(root));
    conditions.extend(health::conditions(root));
    Ok(conditions)
}
