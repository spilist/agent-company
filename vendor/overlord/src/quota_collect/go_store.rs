//! The daemon and the worker binding must agree on the active OpenCode profile.
//! This module also builds in ac-agents. Keep it independent of daemon state.
use rusqlite::{Connection, OpenFlags};
use std::path::Path;

/// Map each required Go usage meter to its label in the daemon snapshot.
pub const GO_METERS: [(&str, &str); 3] = [
    // The daemon emits windows in this order.
    ("rolling", "5h"),
    ("weekly", "7d"),
    ("monthly", "month"),
];

pub(super) enum Profile {
    Legacy,
    Key(String),
    Unsupported,
    Unverified,
}

pub(super) fn profile(home: &Path) -> Profile {
    read(home).unwrap_or(Profile::Unverified)
}

fn valid_key(key: &str) -> bool {
    !key.is_empty() && key.bytes().all(|b| b.is_ascii_graphic())
}

fn read(home: &Path) -> Result<Profile, Box<dyn std::error::Error>> {
    let path = home.join(".local/share/opencode/opencode.db");
    if !path.try_exists()? {
        return Ok(Profile::Legacy);
    }
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.busy_timeout(std::time::Duration::ZERO)?;
    if !db.table_exists(None, "credential")? {
        return Ok(Profile::Legacy);
    }
    // A single statement sees one snapshot, including the check for a second active row.
    let mut query = db.prepare(
        "SELECT CASE WHEN length(CAST(value AS BLOB)) <= 1048576 THEN value END
         FROM credential WHERE integration_id='opencode-go' AND active=1 LIMIT 2",
    )?;
    let mut rows = query.query([])?;
    let Some(row) = rows.next()? else {
        return Ok(Profile::Unverified);
    };
    let value: serde_json::Value = serde_json::from_str(row.get_ref(0)?.as_str()?)?;
    if rows.next()?.is_some() {
        return Ok(Profile::Unverified);
    }
    match value["type"].as_str() {
        Some("key") => match value["key"].as_str() {
            Some(key) if valid_key(key) => Ok(Profile::Key(key.into())),
            _ => Ok(Profile::Unverified),
        },
        Some("oauth" | "external") => Ok(Profile::Unsupported),
        _ => Ok(Profile::Unverified),
    }
}
