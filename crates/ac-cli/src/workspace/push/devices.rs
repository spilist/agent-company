//! Per-device notification route and event preferences.
//!
//! This registry chooses one target per browser device.  Enrollment, authentication,
//! endpoint ownership and coordinating an in-flight send with a switch are the caller's
//! responsibility; an opaque ID alone is not an authorization credential.
use crate::{storage, workspace::Result};
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::{fs::OpenOptions, path::Path};

const LIMIT: i64 = 16;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Route {
    Off,
    Ac,
    Overlord,
}

impl Route {
    fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Ac => "ac",
            Self::Overlord => "overlord",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Device {
    pub route: Route,
    pub endpoint: Option<String>,
    pub decisions: bool,
    pub comments: bool,
    pub decision_after: i64,
    pub comment_after: i64,
}

impl Device {
    pub(super) fn decision_enabled(&self) -> bool {
        crate::workspace::board::generated::decision_enabled(
            self.route != Route::Off,
            self.endpoint.is_some(),
            self.decisions,
        )
    }

    /// Preserve a cutoff through an enabled route switch; start at the current outbox
    /// sequence when a kind becomes enabled, including when an off device resumes.
    pub fn with_cutoffs(mut self, previous: Option<&Self>, sequence: i64) -> Self {
        let was_active = previous.is_some_and(|d| d.route != Route::Off);
        self.decision_after = previous.map_or(0, |d| d.decision_after);
        self.comment_after = previous.map_or(0, |d| d.comment_after);
        if self.route != Route::Off {
            if self.decisions && (!was_active || !previous.is_some_and(|d| d.decisions)) {
                self.decision_after = sequence;
            }
            if self.comments && (!was_active || !previous.is_some_and(|d| d.comments)) {
                self.comment_after = sequence;
            }
        }
        self
    }
}

fn valid_id(id: &str) -> bool {
    (16..=128).contains(&id.len())
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}

fn schema_ready(db: &rusqlite::Connection) -> Result<bool> {
    let mut stmt = db.prepare("SELECT name FROM pragma_table_info('devices')")?;
    let columns: Vec<String> = stmt
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    if columns.is_empty() {
        return Ok(false);
    }
    let present = |name: &str| {
        columns
            .iter()
            .any(|column| column.eq_ignore_ascii_case(name))
    };
    if !["id", "route", "endpoint", "decisions", "comments"]
        .iter()
        .all(|column| present(column))
    {
        return Err("Notification device registry schema is missing required columns".into());
    }
    if ["decision_after", "comment_after"]
        .iter()
        .all(|column| present(column))
    {
        db.prepare(
            "SELECT id,route,endpoint,decisions,comments,decision_after,comment_after FROM devices LIMIT 0",
        )?;
        Ok(true)
    } else {
        Ok(false)
    }
}

fn open(root: &Path) -> Result<rusqlite::Connection> {
    storage::create_directory(root)?;
    let path = root.join("push-devices.sqlite3");
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    match options.open(&path) {
        Ok(_) => (),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
        Err(e) => return Err(e.into()),
    }
    let mut db = storage::database(&path)?;
    if schema_ready(&db)? {
        return Ok(db);
    }
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS devices (
          id TEXT PRIMARY KEY,
          route TEXT NOT NULL CHECK(route IN ('off','ac','overlord')),
          endpoint TEXT UNIQUE,
          decisions INTEGER NOT NULL CHECK(decisions IN (0,1)),
          comments INTEGER NOT NULL CHECK(comments IN (0,1)),
          decision_after INTEGER NOT NULL DEFAULT 0,
          comment_after INTEGER NOT NULL DEFAULT 0,
          CHECK((route = 'off' AND endpoint IS NULL) OR (route <> 'off' AND endpoint IS NOT NULL))
        );",
    )?;
    for column in ["decision_after", "comment_after"] {
        let present: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('devices') WHERE name=?1)",
            [column],
            |r| r.get(0),
        )?;
        if !present {
            tx.execute(
                &format!("ALTER TABLE devices ADD COLUMN {column} INTEGER NOT NULL DEFAULT 0"),
                [],
            )?;
        }
    }
    tx.commit()?;
    Ok(db)
}

fn read(row: &rusqlite::Row<'_>, start: usize) -> rusqlite::Result<Device> {
    let route: String = row.get(start)?;
    let route = match route.as_str() {
        "off" => Route::Off,
        "ac" => Route::Ac,
        "overlord" => Route::Overlord,
        _ => return Err(rusqlite::Error::InvalidQuery),
    };
    Ok(Device {
        route,
        endpoint: row.get(start + 1)?,
        decisions: row.get(start + 2)?,
        comments: row.get(start + 3)?,
        decision_after: row.get(start + 4)?,
        comment_after: row.get(start + 5)?,
    })
}

/// Return no record for an unknown device.  This is not an authorization check.
pub fn get(root: &Path, id: &str) -> Result<Option<Device>> {
    if !valid_id(id) {
        return Err("Invalid notification device ID".into());
    }
    let db = open(root)?;
    Ok(db
        .query_row(
            "SELECT route,endpoint,decisions,comments,decision_after,comment_after FROM devices WHERE id=?1",
            [id],
            |row| read(row, 0),
        )
        .optional()?)
}

/// Remove a device after its caller has serialized this operation with delivery.
pub fn remove(root: &Path, id: &str) -> Result<()> {
    if !valid_id(id) {
        return Err("Invalid notification device ID".into());
    }
    open(root)?.execute("DELETE FROM devices WHERE id=?1", [id])?;
    Ok(())
}

/// Atomically replace a device's one selected target and both preferences.
/// Endpoint ownership and validity must already have been verified by the caller.
pub fn put(root: &Path, id: &str, value: &Device) -> Result<()> {
    if !valid_id(id) {
        return Err("Invalid notification device ID".into());
    }
    match (&value.route, &value.endpoint) {
        (Route::Off, None) => (),
        (Route::Ac | Route::Overlord, Some(endpoint))
            if endpoint.starts_with("https://") && endpoint.len() <= 2048 => {}
        _ => return Err("Invalid notification target for route".into()),
    }
    let mut db = open(root)?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let exists: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM devices WHERE id=?1)",
        [id],
        |r| r.get(0),
    )?;
    let count: i64 = tx.query_row("SELECT count(*) FROM devices", [], |r| r.get(0))?;
    if !exists && count >= LIMIT {
        return Err("Notification device limit reached".into());
    }
    let owned: bool = match &value.endpoint {
        Some(endpoint) => tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM devices WHERE endpoint=?1 AND id<>?2)",
            params![endpoint, id],
            |r| r.get(0),
        )?,
        None => false,
    };
    if owned {
        return Err("Notification endpoint is already assigned to another device".into());
    }
    tx.execute(
        "INSERT INTO devices (id, route, endpoint, decisions, comments, decision_after, comment_after) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(id) DO UPDATE SET route=excluded.route, endpoint=excluded.endpoint, decisions=excluded.decisions, comments=excluded.comments, decision_after=excluded.decision_after, comment_after=excluded.comment_after",
        params![id, value.route.as_str(), value.endpoint, value.decisions, value.comments, value.decision_after, value.comment_after],
    )?;
    tx.commit()?;
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadonlyState {
    pub registered: u32,
    pub enabled: u32,
    pub fingerprint: String,
}

pub fn readonly_state(root: &Path) -> Option<ReadonlyState> {
    let path = root.join("push-devices.sqlite3");
    if !path.try_exists().ok()? {
        return Some(ReadonlyState {
            registered: 0,
            enabled: 0,
            fingerprint: storage::digest(b""),
        });
    }
    let db =
        rusqlite::Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .ok()?;
    db.busy_timeout(std::time::Duration::ZERO).ok()?;
    let columns: Vec<String> = {
        let mut stmt = db
            .prepare("SELECT name FROM pragma_table_info('devices')")
            .ok()?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0)).ok()?;
        rows.collect::<rusqlite::Result<_>>().ok()?
    };
    if columns.is_empty() {
        return None;
    }
    let present = |name: &str| {
        columns
            .iter()
            .any(|column| column.eq_ignore_ascii_case(name))
    };
    let decision = if present("decision_after") {
        "decision_after"
    } else {
        "0"
    };
    let comment = if present("comment_after") {
        "comment_after"
    } else {
        "0"
    };
    let query = format!(
        "SELECT id,route,endpoint,decisions,comments,{decision},{comment} FROM devices ORDER BY id"
    );
    let mut stmt = db.prepare(&query).ok()?;
    let mut rows = stmt.query([]).ok()?;
    let (mut registered, mut enabled) = (0, 0);
    let mut canonical = String::new();
    while let Some(row) = rows.next().ok()? {
        let id: String = row.get(0).ok()?;
        let route: String = row.get(1).ok()?;
        let endpoint: Option<String> = row.get(2).ok()?;
        let decisions: bool = row.get(3).ok()?;
        let comments: bool = row.get(4).ok()?;
        let decision_after: i64 = row.get(5).ok()?;
        let comment_after: i64 = row.get(6).ok()?;
        registered += 1;
        enabled += u32::from(crate::workspace::board::generated::decision_enabled(
            route != "off",
            endpoint.is_some(),
            decisions,
        ));
        canonical.push_str(
            &serde_json::to_string(&(
                &id,
                &route,
                &endpoint,
                decisions,
                comments,
                decision_after,
                comment_after,
            ))
            .ok()?,
        );
        canonical.push('\n');
    }
    Some(ReadonlyState {
        registered,
        enabled,
        fingerprint: storage::digest(canonical.as_bytes()),
    })
}

#[allow(dead_code)]
pub fn counts_readonly(root: &Path) -> Option<(u32, u32)> {
    readonly_state(root).map(|state| (state.registered, state.enabled))
}

/// All configured devices; dispatch must re-check a device when serializing with a switch.
pub fn all(root: &Path) -> Result<Vec<(String, Device)>> {
    let db = open(root)?;
    let mut stmt =
        db.prepare("SELECT id,route,endpoint,decisions,comments,decision_after,comment_after FROM devices ORDER BY id")?;
    let rows = stmt.query_map([], |row| Ok((row.get(0)?, read(row, 1)?)))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

#[cfg(test)]
mod tests;
