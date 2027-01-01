use super::{Result, accounts, overlord, rotation_generated as rules, this_machine};
use crate::storage;
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::{path::Path, sync::Mutex};

mod logs;
mod outcomes;
pub use outcomes::Installed;
#[cfg(test)]
mod period_tests;
#[cfg(test)]
mod tests;
mod totals;

const DAY: u64 = 86_400_000;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS accounts(
    number INTEGER PRIMARY KEY, provider TEXT, account TEXT, UNIQUE(provider,account)
);
CREATE TABLE IF NOT EXISTS samples(
    provider TEXT, account TEXT, at INTEGER, reset INTEGER, used REAL,
    PRIMARY KEY(provider,account,at)
);
CREATE INDEX IF NOT EXISTS idx_samples_at ON samples(at);
CREATE TABLE IF NOT EXISTS sources(
    source TEXT PRIMARY KEY, cli TEXT, cursor TEXT
);
CREATE TABLE IF NOT EXISTS events(
    source TEXT REFERENCES sources(source), event TEXT, at INTEGER,
    provider TEXT, model TEXT, input INTEGER, read INTEGER, write INTEGER,
    output INTEGER, noncached INTEGER, PRIMARY KEY(source,event)
);
";

fn is_busy(error: &rusqlite::Error) -> bool {
    matches!(
        error.sqlite_error_code(),
        Some(rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked)
    )
}

fn open_database(root: &Path, allow_busy: bool) -> Result<(Connection, bool)> {
    let db = storage::database(&root.join("usage.sqlite3"))?;
    db.execute_batch("PRAGMA journal_size_limit = 16777216; PRAGMA max_page_count = 32768;")?;
    // Version 1 dropped stored roles; sources and events restart together so cursors re-read.
    let version = |db: &Connection| db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0));
    if version(&db)? < 1 {
        db.execute_batch("BEGIN IMMEDIATE")?;
        // Another process may have migrated and written since the first look.
        if version(&db)? < 1 {
            db.execute_batch("DROP TABLE IF EXISTS events; DROP TABLE IF EXISTS sources;")?;
            db.execute_batch(SCHEMA)?;
            db.execute_batch("PRAGMA user_version = 1; COMMIT;")?;
        } else {
            db.execute_batch("COMMIT;")?;
        }
    }
    if allow_busy {
        db.busy_timeout(std::time::Duration::ZERO)?;
    }
    let mode: String = db.query_row("PRAGMA journal_mode", [], |r| r.get(0))?;
    if !mode.eq_ignore_ascii_case("wal") {
        match db.execute_batch("PRAGMA journal_mode = WAL;") {
            Ok(()) => {}
            Err(e) if allow_busy && is_busy(&e) => {
                db.busy_timeout(std::time::Duration::from_secs(5))?;
                return Ok((db, false));
            }
            Err(e) => return Err(e.into()),
        }
    }
    match db.execute_batch(SCHEMA) {
        Ok(()) => Ok((db, true)),
        Err(e) if allow_busy && is_busy(&e) => {
            db.busy_timeout(std::time::Duration::from_secs(5))?;
            Ok((db, false))
        }
        Err(e) => Err(e.into()),
    }
}

#[cfg(test)]
fn database(root: &Path) -> Result<Connection> {
    Ok(open_database(root, false)?.0)
}

#[cfg(test)]
fn sample(root: &Path, snapshot: &Value, now: u64) -> Result<()> {
    let mut db = database(root)?;
    db.busy_timeout(std::time::Duration::ZERO)?;
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    record_samples(&tx, snapshot, now)?;
    tx.commit()?;
    Ok(())
}

fn record_samples(tx: &Connection, snapshot: &Value, now: u64) -> Result<()> {
    let accounts = accounts::accounts(snapshot);
    for a in accounts {
        let (Some(id), Some(provider)) = (a["id"].as_str(), a["provider"].as_str()) else {
            continue;
        };
        if id.is_empty() || accounts::matching_account(accounts, id, provider).is_err() {
            continue;
        }
        let Ok(q) = accounts::observed(a, now) else {
            continue;
        };
        let mut windows = a["windows"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|w| matches!(w["label"].as_str(), Some("7d" | "weekly")));
        let Some(w) = windows.next() else { continue };
        if windows.next().is_some() {
            continue;
        }
        let key = storage::digest(id.as_bytes());
        let last = tx.query_row(
            "SELECT max(at) FROM samples WHERE provider=? AND account=?",
            params![provider, key],
            |r| r.get::<_, Option<i64>>(0),
        )?;
        if rules::advances(last.unwrap_or_default() as u64, q.updated_at) {
            tx.execute(
                "INSERT OR IGNORE INTO accounts(provider,account) VALUES (?,?)",
                params![provider, key],
            )?;
            let reset = w["resets_at"]
                .as_u64()
                .filter(|t| *t > 0)
                .and_then(|t| t.checked_mul(1000));
            tx.execute(
                "INSERT INTO samples VALUES (?,?,?,?,?)",
                params![
                    provider,
                    key,
                    q.updated_at as i64,
                    reset.map(|t| t as i64),
                    100.0 - w["remaining"].as_f64().ok_or("missing percentage")?
                ],
            )?;
        }
    }
    tx.execute(
        "DELETE FROM samples WHERE at < ?",
        [now.saturating_sub(7 * DAY) as i64],
    )?;
    Ok(())
}

fn weekly(db: &Connection, since: u64, now: u64) -> Result<Vec<Value>> {
    let mut accounts = std::collections::BTreeMap::new();
    let mut stmt = db.prepare(
        "SELECT provider,number,at,reset,used FROM samples JOIN accounts USING(provider,account) WHERE at BETWEEN ? AND ? ORDER BY at",
    )?;
    let mut rows = stmt.query([since as i64, now as i64])?;
    while let Some(r) = rows.next()? {
        let key = (r.get::<_, String>(0)?, r.get::<_, i64>(1)?);
        let reading = (
            r.get::<_, i64>(2)? as u64,
            r.get::<_, Option<i64>>(3)?.map(|v| v as u64),
            r.get::<_, f64>(4)?,
        );
        let pair = accounts.entry(key).or_insert((reading, reading));
        if pair.1.1 != reading.1 {
            pair.0 = reading
        }
        pair.1 = reading;
    }
    let mut weeks = Vec::new();
    for ((provider, number), ((start, first, before), (at, reset, used))) in accounts {
        let comparable = rules::comparable_week(
            start,
            at,
            first.unwrap_or_default(),
            reset.unwrap_or_default(),
        );
        weeks.push(json!({
            "provider":provider, "number":number, "at":at, "start":start,
            "reset":reset, "used":used, "delta":comparable.then_some(used-before),
            "stale":!rules::reading_fresh(at,now,reset)
        }));
    }
    Ok(weeks)
}

fn query_report(
    db: &Connection,
    holders: logs::Holders,
    since: u64,
    now: u64,
) -> Result<(Vec<Value>, Vec<Value>)> {
    logs::classify(db, holders)?;
    let mut stmt = db.prepare("SELECT usage_role(source,at) AS role,usage_owner(source,at) AS owner,
            cli,provider,model,sum(input),sum(read),sum(write),sum(output),max(at),
            count(*) != count(input) OR count(*) != count(read) OR count(*) != count(write) OR count(*) != count(output),
            sum(noncached) FROM events JOIN sources USING(source)
            WHERE at BETWEEN ? AND ? GROUP BY role,owner,cli,provider,model ORDER BY role,owner,cli,provider,model")?;
    let groups = stmt
        .query_map([since as i64, now as i64], |r| {
            let count = |i| r.get::<_, Option<i64>>(i);
            let name = |i| r.get::<_, String>(i);
            Ok(json!({
                "role":name(0)?, "owner":name(1)?, "cli":name(2)?, "provider":name(3)?, "model":name(4)?,
                "input":count(5)?, "read":count(6)?, "write":count(7)?, "output":count(8)?,
                "at":count(9)?, "partial":r.get::<_,bool>(10)?, "noncached":count(11)?
            }))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    drop(stmt);
    let weeks = weekly(db, since, now)?;
    Ok((groups, weeks))
}

pub fn report(
    root: &Path,
    home: &Path,
    hours: u64,
    base: Option<&str>,
    installs: outcomes::Installs,
) -> Result<Value> {
    if !matches!(hours, 1 | 24 | 168) {
        return Err("invalid interval".into());
    }
    let snapshot = base.and_then(|url| overlord::quotas(url).ok());
    // A cancelled HTTP request can still be indexing the very first batch.
    // Queue local reports behind it, without holding a lock during quota I/O.
    let (now, since, coverage, groups, weeks, refresh) = {
        static REPORT: Mutex<()> = Mutex::new(());
        let _report = REPORT.lock().unwrap_or_else(|e| e.into_inner());
        let now = this_machine::now_ms();
        let since = now - hours * 3_600_000;
        let (db, writable) = open_database(root, true)?;
        let tx = if writable {
            match rusqlite::Transaction::new_unchecked(
                &db,
                rusqlite::TransactionBehavior::Immediate,
            ) {
                Ok(tx) => Some(tx),
                // Another process is writing. Read its last commit for this interval
                // without consuming any new log offsets or claiming a fresh sample.
                Err(e) if is_busy(&e) => None,
                Err(e) => return Err(e.into()),
            }
        } else {
            None
        };
        if let Some(tx) = tx {
            tx.busy_timeout(std::time::Duration::from_secs(5))?;
            let (coverage, holders) = logs::collect(&tx, root, home, now - 7 * DAY, true)?;
            if let Some(snapshot) = &snapshot {
                record_samples(&tx, snapshot, now)?;
            }
            tx.execute("DELETE FROM events WHERE at < ?", [(now - 7 * DAY) as i64])?;
            let (groups, weeks) = query_report(&tx, holders, since, now)?;
            tx.commit()?;
            (now, since, coverage, groups, weeks, true)
        } else {
            db.busy_timeout(std::time::Duration::from_secs(5))?;
            let tx = db.unchecked_transaction()?;
            let (coverage, holders) = logs::collect(&tx, root, home, now - 7 * DAY, false)?;
            let (groups, weeks) = query_report(&tx, holders, since, now)?;
            tx.commit()?;
            (now, since, coverage, groups, weeks, false)
        }
    };
    let (tokens, role_totals) = totals::summarize(&groups, &coverage, !refresh);
    let owner_totals = totals::owners(&groups, &coverage, !refresh);
    let mut devices = super::machines::limits::hosts(root, since, now);
    for device in &mut devices {
        if device["local"] != true {
            device["tokens"] = Value::Null;
        }
    }
    Ok(
        json!({"refreshBlocked":!refresh,"at":now,"since":since,"outcomes":outcomes::read(root,installs,since,now)?,"coverage":coverage,"groups":groups,"tokens":tokens,"role_totals":role_totals,"owner_totals":owner_totals,"devices":devices,"weekly":weeks}),
    )
}

#[cfg(test)]
pub(super) mod test_hooks {
    use std::{
        collections::HashMap,
        path::{Path, PathBuf},
        sync::{Arc, Mutex, OnceLock},
    };

    type Hook = Arc<dyn Fn(&'static str) + Send + Sync>;

    fn hooks() -> &'static Mutex<HashMap<PathBuf, Hook>> {
        static HOOKS: OnceLock<Mutex<HashMap<PathBuf, Hook>>> = OnceLock::new();
        HOOKS.get_or_init(Default::default)
    }

    pub(super) struct Guard(PathBuf);

    impl Drop for Guard {
        fn drop(&mut self) {
            hooks()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&self.0);
        }
    }

    pub(super) fn install(
        root: &Path,
        hook: impl Fn(&'static str) + Send + Sync + 'static,
    ) -> Guard {
        let key = root.to_path_buf();
        hooks()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key.clone(), Arc::new(hook));
        Guard(key)
    }

    pub(super) fn observe(root: &Path, point: &'static str) {
        let hook = hooks()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(root)
            .cloned();
        if let Some(hook) = hook {
            hook(point);
        }
    }
}
