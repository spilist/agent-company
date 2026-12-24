use super::Result;
use crate::workspace::types::{Command, Request};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, PartialEq, serde::Deserialize, serde::Serialize)]
pub(crate) struct Settings {
    pub enabled: bool,
    /// The entries as the commander wrote them, `CLI` or `CLI@HOST`. Private, so that every
    /// reader asks which CLIs are skipped on one named machine instead of comparing raw text.
    skip: Vec<String>,
    #[serde(default)]
    pub models: BTreeMap<String, Vec<String>>,
    pub version: u64,
}

pub(crate) fn default_models() -> BTreeMap<String, Vec<String>> {
    [
        ("agy", vec!["claude-sonnet-5-6", "gemini-helium-high"]),
        ("claude", vec!["sonnet"]),
        (
            "pi",
            vec![
                "deepseek/deepseek-v4.1-flash-santa",
                "deepseek/deepseek-v4.1-flash-eco",
            ],
        ),
    ]
    .into_iter()
    .map(|(cli, models)| {
        (
            cli.to_owned(),
            models.into_iter().map(str::to_owned).collect(),
        )
    })
    .collect()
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
            models: default_models(),
            version: 0,
        }
    }

    /// The entries as stored, for the switch itself and its display only.
    pub(crate) fn entries(&self) -> &[String] {
        &self.skip
    }

    pub(crate) fn models_for(&self, cli: &str) -> Vec<String> {
        self.models.get(cli).cloned().unwrap_or_default()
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

/// This machine's name in its Overlord's roster, the name a `CLI@HOST` entry uses.
pub(crate) fn here(base: &str) -> Result<String> {
    crate::workspace::delivery::overlord::host(base)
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

fn setting_text(db: &Connection, key: &str) -> Result<Option<String>> {
    Ok(db
        .query_row(
            "SELECT document FROM workspace_models WHERE key=?1",
            [key],
            |r| r.get::<_, Option<String>>(0),
        )
        .optional()?
        .flatten())
}

fn store_text(db: &Connection, key: &str, value: &str) -> Result<()> {
    db.execute(
        "INSERT INTO workspace_models(key,document) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET document=excluded.document",
        params![key, value],
    )?;
    Ok(())
}

pub(crate) fn seed(db: &Connection) -> Result<()> {
    if setting_text(db, "seat_loop_models")?.is_none() {
        store_text(
            db,
            "seat_loop_models",
            &serde_json::to_string(&default_models())?,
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

pub(crate) fn settings(db: &Connection) -> Result<Settings> {
    let enabled = setting(db, "seat_loop_enabled")?.unwrap_or(0) != 0;
    let version = setting(db, "seat_loop_version")?.unwrap_or(0).max(0) as u64;
    let mut skip: Vec<String> = skip_keys(db)?
        .into_iter()
        .filter(|(_, value)| *value != 0)
        .filter_map(|(key, _)| key.strip_prefix("seat_loop_skip_").map(str::to_owned))
        .collect();
    skip.sort();
    skip.dedup();
    let models = match setting_text(db, "seat_loop_models")? {
        Some(text) => serde_json::from_str(&text)?,
        None => default_models(),
    };
    Ok(Settings {
        enabled,
        skip,
        models,
        version,
    })
}

fn agents_readable() -> super::Result<()> {
    let path = super::seat::agents_path()?;
    super::rotation::configured(&path).map(|_| ())
}

const SEAT_KEYS: [&str; 1] = ["AC_WORKER_RESUME_KEY"];

pub(crate) fn init_problems(file: &std::collections::BTreeMap<String, String>) -> Vec<String> {
    init_problems_with(file, agents_readable)
}

pub(super) fn init_problems_with(
    file: &std::collections::BTreeMap<String, String>,
    agents_readable: impl FnOnce() -> super::Result<()>,
) -> Vec<String> {
    if !SEAT_KEYS.iter().any(|key| file.contains_key(*key)) {
        return Vec::new();
    }
    let mut problems = Vec::new();
    for key in SEAT_KEYS {
        if file.get(key).is_none_or(|value| value.is_empty()) {
            problems.push(format!(
                "MISSING {key} for the resume tick in the settings file. Fix: write {key} to the settings file (it must name the current main) and restart the service."
            ));
        }
    }
    let store_for_main = file
        .get("STORE")
        .filter(|store| !store.is_empty())
        .or_else(|| file.get("AC_STORE").filter(|store| !store.is_empty()))
        .map(String::as_str);
    if store_for_main.is_none() {
        problems.push(
            "MISSING STORE for the resume tick in the settings file. Fix: run `ac workspace init` so STORE points at this machine's store, then restart the service.".to_owned(),
        );
    }
    if let Some(store) = store_for_main {
        let store = std::path::Path::new(store);
        let main: Option<String> = rusqlite::Connection::open_with_flags(
            store.join("journal.sqlite3"),
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .ok()
        .and_then(|db| {
            db.query_row(
                "SELECT session FROM workspace_commissions WHERE role='main' AND revoked_at IS NULL",
                [],
                |row| row.get::<_, Option<String>>(0),
            )
            .optional()
            .ok()
            .flatten()
            .flatten()
        });
        match &main {
            None if !store.join("journal.sqlite3").exists() => {
                problems.push(format!(
                    "UNVERIFIED AC_WORKER_RESUME_KEY against the current main in {}: the server has not started yet, so there is no bound main. Fix: start the server once, then run `ac workspace init --check` again.",
                    store.join("journal.sqlite3").display()
                ));
            }
            None => {
                problems.push(format!(
                    "UNVERIFIED AC_WORKER_RESUME_KEY against the current main in {}: the store could not be read. Fix: make {} readable or start the server once, then run `ac workspace init --check` again.",
                    store.join("journal.sqlite3").display(),
                    store.join("journal.sqlite3").display()
                ));
            }
            Some(main) => {
                if let Some(resume_key_path) = file.get("AC_WORKER_RESUME_KEY") {
                    let resume = std::fs::read_to_string(resume_key_path).unwrap_or_default();
                    if resume.split_once(':').map(|(name, _)| name) != Some(main.as_str()) {
                        problems.push(format!(
                            "MISMATCH AC_WORKER_RESUME_KEY in the settings file: it names {:?}, but the current main is {:?}. Fix: run `ac workspace key` for {main:?} and point the key at it, then restart the service.",
                            resume.split_once(':').map(|(name, _)| name).unwrap_or("unreadable"),
                            main
                        ));
                    }
                }
                let fallback = store.join("credentials").join(format!("{main}.key"));
                if !fallback.exists() {
                    problems.push(format!(
                        "MISSING store credential for rotation in {}: it does not exist. Fix: run `ac workspace key` for {main:?} and restart the service.",
                        fallback.display()
                    ));
                }
            }
        }
    }
    if let Err(error) = agents_readable() {
        problems.push(format!(
            "UNREADABLE worker-agents.json for rotation: {error}. Fix the optional allowlist or remove its override to use automatic discovery, see Worker Contract.md."
        ));
    }
    problems
}

pub(crate) fn known_cli(name: &str) -> bool {
    ac_agents::worker::worker(name).is_some()
}

fn skip_keys(db: &Connection) -> Result<Vec<(String, i64)>> {
    let mut stmt =
        db.prepare("SELECT key, value FROM workspace_settings WHERE key LIKE 'seat_loop_skip_%'")?;
    let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(Into::into)
}

pub(crate) fn execute(db: &Connection, request: &Request) -> Result<Value> {
    let Command::SeatLoop {
        enabled,
        skip,
        models,
        reason,
        expected,
    } = &request.command
    else {
        return Err("A seat_loop operation is required".into());
    };
    if reason.trim().is_empty() {
        return Err("Seat-loop reason cannot be empty".into());
    }
    for entry in skip {
        let (name, host) = scoped(entry);
        if !known_cli(name) {
            return Err(format!("Unknown CLI {name} in seat-loop skip list").into());
        }
        if host.as_ref().is_some_and(|host| {
            host.is_empty()
                || !host
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        }) {
            return Err(format!(
                "Seat-loop skip entry {entry} must be CLI or CLI@HOST, HOST being a machine's Overlord roster name of letters, digits, - and _"
            )
            .into());
        }
        if host.is_some() && skip.iter().any(|other| other == name) {
            return Err(format!(
                "Seat-loop skip list names {name} for every machine and for one; keep one of them"
            )
            .into());
        }
    }
    if skip.len() != skip.iter().collect::<std::collections::HashSet<_>>().len() {
        return Err("Seat-loop skip list must not repeat a CLI".into());
    }
    if let Some(models) = models {
        for (cli, list) in models {
            if !known_cli(cli) {
                return Err(format!("Unknown CLI {cli} in seat-loop models").into());
            }
            if cli == "agy"
                && list.iter().any(|m| {
                    let m = m.to_ascii_lowercase();
                    m.contains("neon") || m.contains("carbon")
                })
            {
                return Err("agy cannot use Neon or Carbon models".into());
            }
            for model in list {
                if model.is_empty()
                    || model.trim() != model
                    || model.starts_with('-')
                    || model.chars().any(char::is_control)
                    || model.len() > 256
                {
                    return Err(format!("Invalid model {model:?} for {cli}").into());
                }
            }
        }
    }
    let version = setting(db, "seat_loop_version")?.unwrap_or(0).max(0) as u64;
    if *expected != version {
        return Err(
            "Seat loop changed since this page loaded; read the current switch and save again"
                .into(),
        );
    }
    store(db, "seat_loop_enabled", i64::from(*enabled))?;
    for (key, _) in skip_keys(db)? {
        store(db, &key, 0)?;
    }
    for name in skip {
        store(db, &format!("seat_loop_skip_{name}"), 1)?;
    }
    let stored = models
        .clone()
        .unwrap_or_else(|| settings(db).map(|s| s.models).unwrap_or_default());
    store_text(db, "seat_loop_models", &serde_json::to_string(&stored)?)?;
    store(db, "seat_loop_version", (expected + 1) as i64)?;
    Ok(
        serde_json::json!({"enabled": enabled, "skip": skip, "models": stored, "reason": reason, "version": expected + 1}),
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
}
