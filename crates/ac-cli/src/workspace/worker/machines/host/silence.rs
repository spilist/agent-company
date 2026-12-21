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
const SESSION_RECORD_INTERVAL: Duration = Duration::from_secs(60);

fn threshold_ms() -> u64 {
    std::env::var("AC_WORKER_SILENCE_SECONDS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|seconds| *seconds > 0)
        .unwrap_or(1800)
        * 1000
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

pub(in crate::workspace) fn heard_session(root: &Path, session: &str) {
    let written = state(root, Duration::from_millis(200))
        .and_then(|db| Ok(write(&db, &format!("heard_session_{session}"), now())?));
    if written.is_ok()
        && let Ok(mut recorded) = RECORDED.lock()
    {
        recorded
            .get_or_insert_with(HashMap::new)
            .insert(session.to_owned(), Instant::now());
    }
}

struct Clock {
    now: u64,
    since: u64,
    threshold: u64,
}

impl Clock {
    fn silent(&self, db: &Connection, keys: &[String]) -> Result<bool> {
        let mut heard = 0;
        for key in keys {
            heard = heard.max(read(db, key)?.unwrap_or(0));
        }
        Ok(rules::holder_silent(
            heard,
            self.since,
            self.now,
            self.threshold,
        ))
    }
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
    sessions.retain(|session| session != main);
    Ok(sessions)
}

fn holds(journal: &Connection, session: &str) -> rusqlite::Result<bool> {
    journal.query_row(
        "SELECT EXISTS(SELECT 1 FROM tasks t, json_each(t.document,'$.sorties') s
         WHERE t.document->>'$.state.phase' IN ('running','waiting')
         AND s.value->>'id'=t.document->>'current_sortie' AND s.value->>'owner'=?1)",
        [session],
        |r| r.get(0),
    )
}

fn checkpoint(view: &Value, task: &str, name: &str) -> String {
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
        .args(["ls-remote", "origin", &format!("refs/heads/worker/{name}")]);
    match crate::workspace::landing::bounded_for(command, &[], Duration::from_secs(30)) {
        Ok(out) => match String::from_utf8_lossy(&out).split_whitespace().next() {
            Some(commit) => format!(
                "Continue from origin worker/{name} at {commit} (`git fetch origin worker/{name}`)."
            ),
            None => format!(
                "No pushed checkpoint: origin has no worker/{name}, so work after the last report stays on the silent machine."
            ),
        },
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
        let digest = storage::digest(body.as_bytes());
        self.command(
            format!("silence-{task}-{}", &digest[..16]),
            json!({"operation":"comment","thread":task,"body":body}),
        )?;
        Ok(())
    }

    fn expire_peer(&self, row: &Reservation, heard: &str) -> Result<()> {
        let name = &row.name;
        reclaim::return_threads(self.endpoint, &self.key, name)?;
        let view = client::json_call(self.endpoint, &self.key, "state", None)?;
        let grant = reclaim::named(&view["grants"], "id", &json!(format!("{name}-grant")));
        let revoked = grant.is_some_and(|grant| grant["revoked_at"].is_null());
        if revoked {
            self.administer(
                format!("{name}-silence-revoke"),
                json!({"operation":"revoke","grant":format!("{name}-grant"),"reason":format!("{} went silent", row.host)}),
            )?;
        }
        let lost =
            reclaim::named(&view["journal"]["tasks"], "id", &json!(row.task)).is_some_and(|task| {
                let current = &task["current_sortie"];
                matches!(task["state"]["phase"].as_str(), Some("running" | "waiting"))
                    && reclaim::named(&task["sorties"], "id", current)
                        .is_some_and(|s| s["owner"] == *name)
                    && reclaim::named(&task["reports"], "sortie", current).is_none()
            });
        reclaim::return_to_ready(self.endpoint, &self.key, name, &json!(row.task), false)?;
        if lost {
            self.say(&row.task, format!(
                "{} has been silent since {heard}, so worker {name} lost this task: its grant is revoked, the conversation is back with main and the task is ready again. {}",
                row.host, checkpoint(&view, &row.task, name)))?;
        } else if revoked {
            self.say(&row.task, format!(
                "{} has been silent since {heard}, so worker {name}'s grant is revoked and its conversation is back with main; the task keeps its state.",
                row.host))?;
        }
        ledger(self.root)?.execute(
            "UPDATE peer_starts SET state='finished' WHERE name=?1 AND state!='finished'",
            [name],
        )?;
        Ok(())
    }

    fn expire_standing(&self, session: &str, heard: &str) -> Result<()> {
        let mut view = client::json_call(self.endpoint, &self.key, "state", None)?;
        view["actor"] = json!(session);
        for (task, _) in cron_work::stopped(&view) {
            for thread in view["threads"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|t| {
                    t["session"] == session
                        && t["target"]["kind"] == "task"
                        && t["target"]["id"] == task
                })
            {
                let id = thread["id"]
                    .as_str()
                    .ok_or("Conversation has no identity")?;
                let generation = thread["generation"]
                    .as_u64()
                    .ok_or("Conversation has no generation")?;
                let digest = storage::digest(id.as_bytes());
                self.command(
                    format!("{session}-silence-return-{}-{generation}", &digest[..16]),
                    json!({"operation":"return_thread","thread":id,"generation":generation,"session":session}),
                )?;
            }
            reclaim::return_to_ready(self.endpoint, &self.key, session, &json!(task), true)?;
            self.say(&task, format!(
                "{session} has been silent since {heard}, so its turn on this task ended: the conversation is back with main and the task is ready again. Checkpoint unverified: turns of one standing session share its handoff ref, so read this conversation for the last pushed commit."))?;
        }
        Ok(())
    }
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
    write(&db, "silence_alive_at", now)?;
    if recorded != Some(since) {
        write(&db, "silence_since", since)?;
    }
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
        if clock.silent(&db, &[format!("heard_session_{session}")])? && holds(&journal, &session)? {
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
    let clock = Clock {
        now: super::super::now(),
        ..clock
    };
    let ledger = ledger(root)?;
    for name in peers {
        let Some(row) = named_row(&ledger, &name)?.filter(|r| r.state != "finished") else {
            continue;
        };
        let keys = peer_keys(&row);
        if clock.silent(&db, &keys)? {
            let heard = keys
                .iter()
                .filter_map(|k| read(&db, k).ok().flatten())
                .max();
            main.expire_peer(&row, &stamp(&db, heard.unwrap_or(clock.since)))?;
        }
    }
    for session in members {
        let keys = [format!("heard_session_{session}")];
        if clock.silent(&db, &keys)? {
            let heard = read(&db, &keys[0])?;
            main.expire_standing(&session, &stamp(&db, heard.unwrap_or(clock.since)))?;
        }
    }
    Ok(None)
}
