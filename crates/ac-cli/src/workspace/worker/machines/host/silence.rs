use super::{super::now, Reservation, Result, ledger, named_row, open, rules};
use crate::{
    storage,
    workspace::{
        client, credentials, lifecycle, repositories,
        worker::{cron_work, reclaim, resume},
    },
};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    path::Path,
    process::Command,
    sync::Mutex,
    time::{Duration, Instant},
};

const OUTAGE_RESTARTS_OBSERVATION_MS: u64 = 120_000;
pub(in crate::workspace::worker) const MIN_SILENCE_SECONDS: u64 = 900;
pub(in crate::workspace::worker) const SESSION_RECORD_INTERVAL: Duration = Duration::from_secs(60);

fn threshold_seconds(raw: Option<&str>) -> u64 {
    raw.and_then(|value| value.parse::<u64>().ok())
        .filter(|seconds| *seconds > 0)
        .unwrap_or(1800)
        .max(MIN_SILENCE_SECONDS)
}

fn threshold_ms() -> u64 {
    threshold_seconds(std::env::var("AC_WORKER_SILENCE_SECONDS").ok().as_deref())
        .saturating_mul(1000)
}

fn state(root: &Path, wait: Duration) -> Result<Connection> {
    let db = Connection::open(root.join("worker-resume.sqlite"))?;
    db.busy_timeout(wait)?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS seat_state(key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;",
    )?;
    Ok(db)
}

fn write(db: &Connection, key: &str, at: u64) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT INTO seat_state(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![key, at.to_string()],
    )
}

fn read(db: &Connection, key: &str) -> Result<Option<u64>> {
    let value: Option<String> = db
        .query_row("SELECT value FROM seat_state WHERE key=?1", [key], |r| {
            r.get(0)
        })
        .optional()?;
    Ok(value.and_then(|v| v.parse().ok()))
}

pub(in crate::workspace::worker::machines) fn heard_host(root: &Path, host: &str) -> Result<()> {
    write(
        &state(root, Duration::from_secs(5))?,
        &format!("heard_host_{host}"),
        now(),
    )?;
    Ok(())
}

static RECORDED: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);
pub(in crate::workspace) fn heard_due(session: &str) -> bool {
    RECORDED.lock().is_ok_and(|recorded| {
        recorded
            .as_ref()
            .and_then(|recorded| recorded.get(session))
            .is_none_or(|at| at.elapsed() >= SESSION_RECORD_INTERVAL)
    })
}

pub(in crate::workspace) fn heard_session(root: &Path, session: &str) -> Result<()> {
    write(
        &state(root, Duration::from_secs(2))?,
        &format!("heard_session_{session}"),
        now(),
    )?;
    if let Ok(mut recorded) = RECORDED.lock() {
        recorded
            .get_or_insert_with(HashMap::new)
            .insert(session.to_owned(), Instant::now());
    }
    Ok(())
}

struct Clock {
    now: u64,
    since: u64,
    threshold: u64,
}

impl Clock {
    fn silent(&self, db: &Connection, keys: &[String]) -> Result<bool> {
        Ok(rules::holder_silent(
            last_heard(db, keys)?.unwrap_or(0),
            self.since,
            self.now,
            self.threshold,
        ))
    }
}

fn last_heard(db: &Connection, keys: &[String]) -> Result<Option<u64>> {
    let mut heard = None;
    for key in keys {
        let slack = if key.starts_with("heard_session_") {
            SESSION_RECORD_INTERVAL.as_millis() as u64
        } else {
            0
        };
        if let Some(at) = read(db, key)? {
            heard = heard.max(Some(at + slack));
        }
    }
    Ok(heard)
}

fn peer_keys(row: &Reservation) -> Vec<String> {
    vec![
        format!("heard_host_{}", row.host),
        format!("heard_session_{}", row.name),
    ]
}

fn standing(journal: &Connection, main: &str) -> Result<Vec<String>> {
    let mut statement = journal.prepare(
        "SELECT DISTINCT session FROM workspace_grants WHERE revoked_at IS NULL
         AND document->>'$.scope.kind'='company'
         AND EXISTS(SELECT 1 FROM json_each(document,'$.capabilities') c WHERE c.value='work')",
    )?;
    let rows = statement.query_map([], |r| r.get::<_, String>(0))?;
    let mut sessions = rows.collect::<rusqlite::Result<Vec<_>>>()?;
    sessions.retain(|session| session != main && session.starts_with("cron-"));
    Ok(sessions)
}

fn holds(journal: &Connection, session: &str, phase: &str) -> rusqlite::Result<bool> {
    journal.query_row(
        "SELECT EXISTS(SELECT 1 FROM tasks t, json_each(t.document,'$.sorties') s
         WHERE t.document->>'$.state.phase'=?2
         AND s.value->>'id'=t.document->>'current_sortie' AND s.value->>'owner'=?1)",
        [session, phase],
        |r| r.get(0),
    )
}

fn unread_or_finished_route(journal: &Connection, session: &str) -> rusqlite::Result<bool> {
    journal.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_threads th JOIN workspace_comments c ON c.thread=th.id
           WHERE th.session=?1 AND c.actor!=?1 AND NOT EXISTS(
             SELECT 1 FROM workspace_acknowledgements a WHERE a.comment=c.id AND a.session=?1))
         OR EXISTS(SELECT 1 FROM workspace_threads th JOIN tasks t ON th.target_key='task:'||t.id
           WHERE th.session=?1 AND t.document->>'$.state.phase' NOT IN ('running','waiting'))",
        [session],
        |r| r.get(0),
    )
}

static CHECKED: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);
const AMENDED_WAIT_CHECK_INTERVAL: Duration = Duration::from_secs(300);

fn check_due(journal: &Connection, session: &str) -> Result<bool> {
    if holds(journal, session, "running")? || unread_or_finished_route(journal, session)? {
        return Ok(true);
    }
    if !holds(journal, session, "waiting")? {
        return Ok(false);
    }
    Ok(CHECKED.lock().is_ok_and(|mut checked| {
        let checked = checked.get_or_insert_with(HashMap::new);
        let due = checked
            .get(session)
            .is_none_or(|at| at.elapsed() >= AMENDED_WAIT_CHECK_INTERVAL);
        if due {
            checked.insert(session.to_owned(), Instant::now());
        }
        due
    }))
}

fn checkpoint(view: &Value, task: &str, refs: &[String]) -> String {
    let unverified = |why: String| format!("Checkpoint unverified: {why}.");
    let slug = match reclaim::repository(view, &json!(task)) {
        Ok(slug) => slug,
        Err(error) => return unverified(error.to_string()),
    };
    let Some(path) = repositories::checkout(&slug) else {
        return unverified(format!("this controller has no checkout of {slug}"));
    };
    let mut command = Command::new("git");
    command
        .current_dir(&path)
        .env("GIT_TERMINAL_PROMPT", "0")
        .args(["ls-remote", "origin"])
        .args(refs.iter().map(|name| format!("refs/heads/worker/{name}")));
    let names = refs
        .iter()
        .map(|name| format!("worker/{name}"))
        .collect::<Vec<_>>()
        .join(" or ");
    match crate::workspace::landing::bounded_for(command, &[], Duration::from_secs(30)) {
        Ok(out) => {
            let out = String::from_utf8_lossy(&out);
            let found = refs.iter().find_map(|name| {
                let wanted = format!("refs/heads/worker/{name}");
                out.lines().find_map(|line| {
                    let (commit, reference) = line.split_once('\t')?;
                    (reference == wanted).then(|| (name, commit.to_owned()))
                })
            });
            match found {
                Some((name, commit)) => format!(
                    "Continue from origin worker/{name} at {commit} (`git fetch origin worker/{name}`)."
                ),
                None => format!(
                    "No pushed checkpoint: origin has no {names}, so work after the last report stays on the silent machine."
                ),
            }
        }
        Err(error) => unverified(format!("origin could not be read: {error}")),
    }
}

struct Main<'a> {
    root: &'a Path,
    endpoint: &'a str,
    session: String,
    key: std::path::PathBuf,
}

impl Main<'_> {
    fn administer(&self, key: String, command: Value) -> Result<Value> {
        let request = json!({"key":key,"acting":self.session,"command":command});
        let admin = self.root.join("administration.key");
        client::acting_call(
            self.endpoint,
            &admin,
            Some(&self.key),
            "commands",
            Some(&request),
        )
    }

    fn command(&self, key: String, command: Value) -> Result<Value> {
        let request = json!({"key":key,"acting":null,"command":command});
        client::acting_call(self.endpoint, &self.key, None, "commands", Some(&request))
    }

    fn say(&self, task: &str, body: String) -> Result<()> {
        self.command(
            key("silence-comment", &format!("{task}\n{body}")),
            json!({"operation":"comment","thread":task,"body":body}),
        )?;
        Ok(())
    }

    fn expire_peer(
        &self,
        row: &Reservation,
        silent: &dyn Fn() -> Result<Option<String>>,
    ) -> Result<()> {
        let name = &row.name;
        let before = client::json_call(self.endpoint, &self.key, "state", None)?;
        let Some(heard) = silent()? else {
            return Ok(());
        };
        let grant = reclaim::named(&before["grants"], "id", &json!(format!("{name}-grant")));
        let live = grant.is_some_and(|grant| grant["revoked_at"].is_null());
        if live {
            self.administer(
                key("silence-revoke", name),
                json!({"operation":"revoke","grant":format!("{name}-grant"),"reason":format!("{} went silent", row.host)}),
            )?;
        }
        let view = client::json_call(self.endpoint, &self.key, "state", None)?;
        let task = reclaim::named(&view["journal"]["tasks"], "id", &json!(row.task));
        let lost = task.and_then(|task| {
            let current = &task["current_sortie"];
            (matches!(task["state"]["phase"].as_str(), Some("running" | "waiting"))
                && reclaim::named(&task["sorties"], "id", current)
                    .is_some_and(|s| s["owner"] == *name)
                && reclaim::named(&task["reports"], "sortie", current).is_none())
            .then(|| current.clone())
        });
        if lost.is_some() {
            let refs = [format!("{name}-{}", row.task), name.clone()];
            self.say(&row.task, format!(
                "{} has been silent since {heard}, so worker {name} lost this task: its grant is revoked, the conversation is back with main and the task is ready again. {}",
                row.host, checkpoint(&view, &row.task, &refs)))?;
        } else if live {
            self.say(&row.task, format!(
                "{} has been silent since {heard}, so worker {name}'s grant is revoked and its conversation is back with main; the task keeps its state.",
                row.host))?;
        }
        if let Some(sortie) = &lost {
            reclaim::return_to_ready(
                self.endpoint,
                &self.key,
                name,
                &json!(row.task),
                Some(sortie),
                false,
            )?;
        }
        reclaim::return_threads(self.endpoint, &self.key, name)?;
        ledger(self.root)?.execute(
            "UPDATE peer_starts SET state='finished' WHERE name=?1 AND state!='finished'",
            [name],
        )?;
        Ok(())
    }

    fn expire_standing(
        &self,
        session: &str,
        silent: &dyn Fn() -> Result<Option<String>>,
    ) -> Result<()> {
        let mut view = client::json_call(self.endpoint, &self.key, "state", None)?;
        let Some(heard) = silent()? else {
            return Ok(());
        };
        view["actor"] = json!(session);
        for (task, sortie) in cron_work::stopped(&view) {
            let refs = [format!("{session}-{task}")];
            self.say(&task, format!(
                "{session} has been silent since {heard}, so its turn on this task ended: the task is ready again and its conversation goes back to main. {}",
                checkpoint(&view, &task, &refs)))?;
            reclaim::return_to_ready(
                self.endpoint,
                &self.key,
                session,
                &json!(task),
                Some(&json!(sortie)),
                true,
            )?;
        }
        let mut view = client::json_call(self.endpoint, &self.key, "state", None)?;
        view["actor"] = json!(session);
        for (thread, generation) in cron_work::returnable(&view) {
            if silent()?.is_none() {
                return Ok(());
            }
            self.command(
                key("silence-return", &format!("{session}\n{thread}\n{generation}")),
                json!({"operation":"return_thread","thread":thread,"generation":generation,"session":session}),
            )?;
        }
        Ok(())
    }
}

fn key(kind: &str, identity: &str) -> String {
    let digest = storage::digest(identity.as_bytes());
    format!("{kind}-{}", &digest[..32])
}

fn stamp(db: &Connection, ms: u64) -> String {
    db.query_row(
        "SELECT strftime('%Y-%m-%dT%H:%M:%SZ', ?1, 'unixepoch')",
        [(ms / 1000) as i64],
        |r| r.get::<_, String>(0),
    )
    .unwrap_or_else(|_| "an unknown time".into())
}

pub(in crate::workspace) fn tick(root: &Path, endpoint: &str) -> Result<Option<Duration>> {
    let db = state(root, Duration::from_secs(5))?;
    let now = now();
    let alive = read(&db, "silence_alive_at")?.unwrap_or(0);
    let recorded = read(&db, "silence_since")?;
    let since = rules::observing_since(
        alive,
        recorded.unwrap_or(now),
        now,
        OUTAGE_RESTARTS_OBSERVATION_MS,
    );
    db.execute_batch("BEGIN IMMEDIATE")?;
    let marked = write(&db, "silence_alive_at", now).and_then(|_| {
        if recorded != Some(since) {
            write(&db, "silence_since", since)?;
        }
        Ok(())
    });
    db.execute_batch(if marked.is_ok() { "COMMIT" } else { "ROLLBACK" })?;
    marked?;
    let clock = Clock {
        now,
        since,
        threshold: threshold_ms(),
    };
    let journal = storage::read_database(&root.join("journal.sqlite3"))?;
    let Some(main) = lifecycle::main_session(&journal)? else {
        return Ok(None);
    };
    let mut peers = Vec::new();
    for row in open(root)? {
        if clock.silent(&db, &peer_keys(&row))? {
            peers.push(row.name);
        }
    }
    let mut members = Vec::new();
    for session in standing(&journal, &main)? {
        if clock.silent(&db, &[format!("heard_session_{session}")])?
            && check_due(&journal, &session)?
        {
            members.push(session);
        }
    }
    if peers.is_empty() && members.is_empty() {
        return Ok(None);
    }
    let key = credentials::path(root, Some(&main))?;
    if !key.exists() {
        return Err(
            format!("Mint the current main's key with ac workspace key STORE {main}").into(),
        );
    }
    let main = Main {
        root,
        endpoint,
        session: main,
        key,
    };
    let lock = fs::File::create(root.join("worker-seat.lock"))?;
    lock.lock()?;
    let _launch = resume::serialize_launches(root)?;
    let ledger = ledger(root)?;
    let still_silent = |keys: Vec<String>| {
        let db = &db;
        let clock = &clock;
        move || -> Result<Option<String>> {
            let now = Clock {
                now: super::super::now(),
                since: clock.since,
                threshold: clock.threshold,
            };
            if !now.silent(db, &keys)? {
                return Ok(None);
            }
            Ok(Some(stamp(
                db,
                last_heard(db, &keys)?.unwrap_or(clock.since),
            )))
        }
    };
    let mut problems = Vec::new();
    for name in peers {
        let Some(row) = named_row(&ledger, &name)?.filter(|r| r.state != "finished") else {
            continue;
        };
        if let Err(error) = main.expire_peer(&row, &still_silent(peer_keys(&row))) {
            problems.push(format!("{name}: {error}"));
        }
    }
    for session in members {
        let keys = vec![format!("heard_session_{session}")];
        if let Err(error) = main.expire_standing(&session, &still_silent(keys)) {
            problems.push(format!("{session}: {error}"));
        }
    }
    if problems.is_empty() {
        Ok(None)
    } else {
        Err(problems.join("; ").into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_configured_threshold_below_the_minimum_is_raised_to_it_and_large_values_saturate() {
        assert_eq!(threshold_seconds(None), 1800);
        assert_eq!(threshold_seconds(Some("nonsense")), 1800);
        assert_eq!(threshold_seconds(Some("0")), 1800);
        assert_eq!(threshold_seconds(Some("120")), MIN_SILENCE_SECONDS);
        assert_eq!(threshold_seconds(Some("300")), MIN_SILENCE_SECONDS);
        assert_eq!(threshold_seconds(Some("900")), 900);
        assert_eq!(threshold_seconds(Some("1800")), 1800);
        assert_eq!(
            threshold_seconds(Some("18446744073709552")).saturating_mul(1000),
            u64::MAX
        );
    }
}
