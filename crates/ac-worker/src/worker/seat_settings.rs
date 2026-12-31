use super::Result;
use crate::types::{Command, Request};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct Settings {
    pub enabled: bool,
    /// The entries as the commander wrote them, `CLI` or `CLI@HOST`. Private, so that every
    /// reader asks which CLIs are skipped on one named machine instead of comparing raw text.
    skip: Vec<String>,
    pub models: BTreeMap<String, Vec<String>>,
    /// Operator intent for a logical route. Absence is unknown, not active.
    #[serde(default)]
    pub route_intents: Option<BTreeMap<String, Option<RouteIntent>>>,
    pub version: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub struct RouteIntent {
    pub paused: bool,
    pub revision: u64,
}

/// One stored entry as its CLI and the machine it is limited to, if any.
fn scoped(entry: &str) -> (&str, Option<String>) {
    match entry.split_once('@') {
        Some((cli, host)) => (cli, Some(host.to_owned())),
        None => (entry, None),
    }
}

impl Settings {
    #[cfg(test)]
    pub(crate) fn skipping(skip: &[&str]) -> Self {
        Self {
            enabled: true,
            skip: skip.iter().map(|s| (*s).to_owned()).collect(),
            ..Self::default()
        }
    }

    /// The entries as stored, for the switch itself and its display only.
    pub(crate) fn entries(&self) -> &[String] {
        &self.skip
    }

    pub(crate) fn models_for(&self, cli: &str) -> &[String] {
        self.models.get(cli).map_or(&[], Vec::as_slice)
    }

    /// The CLIs skipped on HOST, as plain CLI names.
    pub(crate) fn skipped_for(&self, host: &str) -> Vec<String> {
        let mut names: Vec<String> = self
            .skip
            .iter()
            .map(|entry| scoped(entry))
            .filter(|(_, scope)| super::rotation_generated::skip_covers(scope, host))
            .map(|(cli, _)| cli.to_owned())
            .collect();
        names.sort();
        names.dedup();
        names
    }

    /// The CLIs skipped on this machine. Its own name is read only when an entry names a
    /// machine, and a failed read is an error: guessing would turn a skipped CLI back on.
    pub(crate) fn skipped_here(
        &self,
        name: impl FnOnce() -> Result<String>,
    ) -> Result<Vec<String>> {
        if self.skip.iter().all(|entry| scoped(entry).1.is_none()) {
            return Ok(self.skipped_for(""));
        }
        let host = name().map_err(|error| {
            format!("A skip entry names a machine and this machine's own name is unread: {error}")
        })?;
        Ok(self.skipped_for(&host))
    }

    /// Every CLI some entry skips, for a machine whose name is unread: shown as skipped rather
    /// than guessed to be on.
    pub(crate) fn skipped_anywhere(&self) -> Vec<String> {
        let mut names: Vec<String> = self.skip.iter().map(|e| scoped(e).0.to_owned()).collect();
        names.sort();
        names.dedup();
        names
    }

    /// Entries naming a machine that is none of KNOWN, which therefore skip nothing.
    pub(crate) fn unknown(&self, known: &[&str]) -> Vec<String> {
        self.skip
            .iter()
            .filter(|entry| {
                scoped(entry)
                    .1
                    .is_some_and(|host| !known.contains(&host.as_str()))
            })
            .cloned()
            .collect()
    }
}

pub(super) fn plain(value: &str) -> bool {
    !value.is_empty()
        && value.trim() == value
        && !value.starts_with('-')
        && !value.chars().any(char::is_control)
        && value.len() <= 256
}

fn setting(db: &Connection, key: &str) -> Result<Option<i64>> {
    Ok(db
        .query_row(
            "SELECT value FROM workspace_settings WHERE key=?1",
            [key],
            |r| r.get(0),
        )
        .optional()?)
}

const SKIP: &str = "seat_loop_skip_";
const MODEL: &str = "seat_loop_model/";
const ROUTE: &str = "seat_loop_route/";
const ROUTE_SEQUENCE: &str = "seat_loop_route_sequence";
const MAX_ROUTES: usize = 50;

fn route_name(host: &str) -> bool {
    !host.is_empty()
        && host.trim() == host
        && host.len() <= 256
        && !host.chars().any(char::is_control)
}

fn route_intents(db: &Connection) -> Result<BTreeMap<String, Option<RouteIntent>>> {
    let sequence = setting(db, ROUTE_SEQUENCE)?.unwrap_or(0);
    if !(0..=i64::MAX / 2).contains(&sequence) {
        return Err("Stored route intent sequence is invalid".into());
    }
    let mut routes = BTreeMap::new();
    let mut revisions = BTreeMap::<u64, Vec<String>>::new();
    let entries = keys(db, ROUTE)?;
    if entries.len() > MAX_ROUTES {
        return Err("Stored route intents exceed the limit".into());
    }
    for (key, value) in entries {
        let host = &key[ROUTE.len()..];
        let route = (value >= 2 && value / 2 <= sequence).then(|| RouteIntent {
            paused: value % 2 == 0,
            revision: (value / 2) as u64,
        });
        if let Some(route) = &route {
            revisions
                .entry(route.revision)
                .or_default()
                .push(host.to_owned());
        }
        // Unsupported names are absent from the readable map, hence unknown.
        // Preserve their raw keys and still count them towards the storage bound.
        if route_name(host) {
            routes.insert(host.to_owned(), route);
        }
    }
    // Global sequence assigns a distinct revision to every actual route edit.
    for hosts in revisions.values().filter(|hosts| hosts.len() > 1) {
        for host in hosts {
            if let Some(route) = routes.get_mut(host) {
                *route = None;
            }
        }
    }
    Ok(routes)
}

// Do not let repairing one side of a duplicate revision silently validate the other.
fn route_collisions(db: &Connection) -> Result<Vec<Vec<String>>> {
    let sequence = setting(db, ROUTE_SEQUENCE)?.unwrap_or(0);
    let mut revisions = BTreeMap::<i64, Vec<String>>::new();
    for (key, value) in keys(db, ROUTE)? {
        if value >= 2 && value / 2 <= sequence {
            revisions
                .entry(value / 2)
                .or_default()
                .push(key[ROUTE.len()..].to_owned());
        }
    }
    Ok(revisions
        .into_values()
        .filter(|hosts| hosts.len() > 1)
        .collect())
}

pub fn seed(db: &Connection) -> Result<()> {
    for (model, place) in ac_agents::worker::FIRST_MODELS {
        db.execute(
            "INSERT OR IGNORE INTO workspace_settings(key,value) VALUES(?1,?2)",
            params![format!("{MODEL}{model}"), place],
        )?;
    }
    Ok(())
}

fn store(db: &Connection, key: &str, value: i64) -> Result<()> {
    db.execute(
        "INSERT INTO workspace_settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![key, value],
    )?;
    Ok(())
}

pub fn settings(db: &Connection) -> Result<Settings> {
    let enabled = setting(db, "seat_loop_enabled")?.unwrap_or(0) != 0;
    let version = setting(db, "seat_loop_version")?.unwrap_or(0).max(0) as u64;
    let mut skip: Vec<String> = keys(db, SKIP)?
        .into_iter()
        .filter(|(_, value)| *value != 0)
        .filter_map(|(key, _)| key.strip_prefix(SKIP).map(str::to_owned))
        .collect();
    skip.sort();
    skip.dedup();
    let mut models = BTreeMap::<_, Vec<_>>::new();
    for (key, place) in keys(db, MODEL)? {
        if let Some((cli, model)) = key[MODEL.len()..].split_once('/').filter(|_| place != 0) {
            models
                .entry(cli.to_owned())
                .or_default()
                .push(model.to_owned());
        }
    }
    Ok(Settings {
        enabled,
        skip,
        models,
        route_intents: route_intents(db).ok(),
        version,
    })
}

pub(super) fn saved(store: &std::path::Path) -> Result<Settings> {
    settings(&crate::storage::read_database(
        &store.join("journal.sqlite3"),
    )?)
}

pub(crate) fn known_cli(name: &str) -> bool {
    ac_agents::worker::worker(name).is_some()
}

fn keys(db: &Connection, prefix: &str) -> Result<Vec<(String, i64)>> {
    let mut stmt = db.prepare(
        "SELECT key, value FROM workspace_settings WHERE key GLOB ?1||'*' ORDER BY value",
    )?;
    let rows = stmt.query_map([prefix], |r| Ok((r.get(0)?, r.get(1)?)))?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(Into::into)
}

pub fn execute(db: &Connection, request: &Request) -> Result<Value> {
    let Command::SeatLoop {
        enabled,
        skip,
        models,
        route_intents,
        reason,
        expected,
    } = &request.command
    else {
        return Err("A seat_loop operation is required".into());
    };
    if reason.trim().is_empty() {
        return Err("Automatic starts reason cannot be empty".into());
    }
    for entry in skip {
        let (name, host) = scoped(entry);
        if !known_cli(name) {
            return Err(format!("Unknown CLI {name} in automatic starts skip list").into());
        }
        if host.as_ref().is_some_and(|host| {
            host.is_empty()
                || !host
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        }) {
            return Err(format!(
                "Skip entry {entry} must be CLI or CLI@HOST, HOST being a machine's Overlord roster name of letters, digits, - and _"
            )
            .into());
        }
        if host.is_some() && skip.iter().any(|other| other == name) {
            return Err(format!(
                "The skip list names {name} for every machine and for one; keep one of them"
            )
            .into());
        }
    }
    if skip.len() != skip.iter().collect::<std::collections::HashSet<_>>().len() {
        return Err("The skip list must not repeat a CLI".into());
    }
    for (cli, list) in models.iter().flatten() {
        if !known_cli(cli) {
            return Err(format!("Unknown CLI {cli} in seat-loop models").into());
        }
        if cli == "pi" && list.is_empty() {
            return Err("Pi needs at least one model".into());
        }
        for model in list {
            let name = model.to_ascii_lowercase();
            if cli == "agy" && (name.contains("neon") || name.contains("carbon")) {
                return Err("agy cannot use Neon or Carbon models".into());
            }
            if !plain(model) || list.iter().filter(|m| *m == model).count() > 1 {
                return Err(format!("Invalid or repeated model {model:?} for {cli}").into());
            }
        }
    }
    let version = setting(db, "seat_loop_version")?.unwrap_or(0).max(0) as u64;
    if *expected != version {
        return Err(
            "Automatic starts changed since this page loaded; read the current switch and save again"
                .into(),
        );
    }
    // Old clients omit this field. Per-route corruption is unknown for that route;
    // corruption of the shared sequence makes all routes unknown.
    let stored_routes = self::route_intents(db);
    let routes;
    let mut sequence = None;
    let mut route_writes = Vec::new();
    let mut quarantine = Vec::new();
    if let Some(edits) = route_intents {
        let mut changed = stored_routes?;
        let unsupported = keys(db, ROUTE)?.len() - changed.len();
        for hosts in route_collisions(db)? {
            if hosts.iter().any(|host| edits.contains_key(host))
                && !hosts.iter().all(|host| edits.contains_key(host))
            {
                return Err(
                    "All routes sharing a corrupt revision must be explicitly resolved together"
                        .into(),
                );
            }
        }
        let mut next = setting(db, ROUTE_SEQUENCE)?.unwrap_or(0);
        let before = next;
        for (host, edit) in edits {
            if !route_name(host) {
                return Err("Route name must be nonblank, unpadded, without control characters and at most 256 bytes".into());
            }
            let desired = crate::threads::generated::route_desired(*edit);
            let same = match changed.get(host) {
                None => desired.is_none(),
                Some(None) => false,
                Some(Some(route)) => Some(route.paused) == desired,
            };
            let reaffirm = matches!(
                edit,
                crate::threads::generated::RouteEdit::ReconfirmActive
                    | crate::threads::generated::RouteEdit::ReconfirmPaused
            );
            if same && !reaffirm {
                continue;
            }
            next = next
                .checked_add(1)
                .filter(|n| *n <= i64::MAX / 2)
                .ok_or("Route intent sequence exhausted")?;
            let value = desired.map(|paused| RouteIntent {
                paused,
                revision: next as u64,
            });
            if let Some(route) = &value {
                changed.insert(host.clone(), Some(route.clone()));
            } else {
                changed.remove(host);
            }
            route_writes.push((host.clone(), value));
        }
        if changed.len() + unsupported > MAX_ROUTES {
            return Err("At most 50 route intents may be kept".into());
        }
        if next > before {
            // A future revision must not become valid merely because an unrelated
            // route advanced the sequence. Negation retains the corrupt value.
            for (key, value) in keys(db, ROUTE)? {
                if value >= 2 && value / 2 > before {
                    quarantine.push((key, -value));
                }
            }
        }
        routes = Some(changed);
        sequence = Some(next);
    } else {
        routes = stored_routes.ok();
    }
    store(db, "seat_loop_enabled", i64::from(*enabled))?;
    for (key, _) in keys(db, SKIP)? {
        store(db, &key, 0)?;
    }
    for name in skip {
        store(db, &format!("{SKIP}{name}"), 1)?;
    }
    for (cli, list) in models.iter().flatten() {
        for (key, _) in keys(db, &format!("{MODEL}{cli}/"))? {
            store(db, &key, 0)?;
        }
        for (place, model) in (1..).zip(list) {
            store(db, &format!("{MODEL}{cli}/{model}"), place)?;
        }
    }
    if let Some(sequence) = sequence {
        for (key, value) in quarantine {
            store(db, &key, value)?;
        }
        for (host, route) in route_writes {
            let key = format!("{ROUTE}{host}");
            if let Some(route) = route {
                store(
                    db,
                    &key,
                    (route.revision as i64) * 2 + i64::from(!route.paused),
                )?;
            } else {
                db.execute("DELETE FROM workspace_settings WHERE key=?1", [&key])?;
            }
        }
        store(db, ROUTE_SEQUENCE, sequence)?;
    }
    store(db, "seat_loop_version", (expected + 1) as i64)?;
    Ok(
        serde_json::json!({"enabled": enabled, "skip": skip, "models": models, "route_intents": routes, "reason": reason, "version": expected + 1}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scoped_entry_is_split_once_and_an_unread_own_name_refuses_instead_of_unskipping() {
        let seat = Settings::skipping(&["alpha", "beta@peer-a", "gamma@peer-c"]);
        assert_eq!(seat.skipped_for("peer-a"), ["alpha", "beta"]);
        assert_eq!(seat.skipped_for("peer-b"), ["alpha"]);
        assert_eq!(seat.unknown(&["peer-a", "peer-b"]), ["gamma@peer-c"]);
        assert_eq!(seat.skipped_anywhere(), ["alpha", "beta", "gamma"]);
        assert_eq!(
            seat.skipped_here(|| Ok("peer-c".into())).unwrap(),
            ["alpha", "gamma"]
        );
        assert!(seat.skipped_here(|| Err("down".into())).is_err());
        // Without a scoped entry the name is never asked for.
        let plain = Settings::skipping(&["alpha"]);
        assert_eq!(
            plain.skipped_here(|| Err("down".into())).unwrap(),
            ["alpha"]
        );
    }

    #[test]
    fn an_unreadable_start_setting_is_an_error_and_never_its_default() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE workspace_settings(key TEXT PRIMARY KEY, value)")
            .unwrap();
        let root = tempfile::tempdir().unwrap();
        let journal = crate::journal::Journal {
            schema: "",
            store: String::new(),
            observed_at: String::new(),
            missions: Vec::new(),
            tasks: Vec::new(),
            outcomes: Vec::new(),
            entries: Vec::new(),
        };
        let seat = || super::super::machines::seat(root.path(), &db, &journal, &[], false);
        assert!(!seat().unwrap().enabled);
        db.execute_batch("INSERT INTO workspace_settings VALUES('seat_loop_enabled','yes')")
            .unwrap();
        assert!(seat().is_err());
    }
}
