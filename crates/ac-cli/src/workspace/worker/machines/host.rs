//! A peer with no session asks the controller, through one command bound to its host, to reserve
//! ready work, register the CLI it started, raise a trust dialog and finish. The main key never
//! leaves the controller; the peer receives one session key with work on one task.
use super::{Result, Survey, history, pull::input, rules, seat};
use crate::{
    storage,
    workspace::{
        client, credentials, lifecycle,
        worker::{named, reclaim, resume, seat_settings, source, trust_alert},
    },
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};

mod offers;
pub(in crate::workspace) mod retire;
const TABLE: &str = "CREATE TABLE IF NOT EXISTS peer_starts(name TEXT PRIMARY KEY, task TEXT NOT NULL, host TEXT NOT NULL, expected TEXT NOT NULL, generation INTEGER NOT NULL, reserved_at INTEGER NOT NULL, agent TEXT, state TEXT NOT NULL CHECK(state IN ('reserved','registered','finished'))) STRICT;";

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(in crate::workspace::worker) enum Request {
    Discover {
        survey: Survey,
        free_slots: usize,
        #[serde(default)]
        held: Option<Vec<String>>,
    },
    Reserve {
        choice: Value,
        survey: Survey,
        repositories: Vec<String>,
        free_slots: usize,
        #[serde(default)]
        held: Option<Vec<String>>,
    },
    Register {
        name: String,
        agent: String,
        provider_session: String,
    },
    Trust {
        name: String,
        agent: String,
        request: String,
    },
    Finish {
        name: String,
        gone: bool,
    },
}

/// One reservation of a ready task for a peer, open until that host finishes it.
pub(in crate::workspace::worker) struct Reservation {
    pub name: String,
    pub task: String,
    pub host: String,
    expected: Value,
    generation: i64,
    pub reserved_at: i64,
    state: String,
}

fn read(row: &rusqlite::Row) -> rusqlite::Result<Reservation> {
    let expected: String = row.get(3)?;
    Ok(Reservation {
        name: row.get(0)?,
        task: row.get(1)?,
        host: row.get(2)?,
        expected: serde_json::from_str(&expected).unwrap_or(Value::Null),
        generation: row.get(4)?,
        reserved_at: row.get(5)?,
        state: row.get(6)?,
    })
}

const COLUMNS: &str =
    "SELECT name,task,host,expected,generation,reserved_at,state FROM peer_starts";

pub(super) fn ledger(store: &Path) -> Result<Connection> {
    let db = seat::reserved_db(store)?;
    db.execute_batch(TABLE)?;
    Ok(db)
}

fn read_ledger(store: &Path, wait: bool) -> Result<Option<Connection>> {
    let path = store.join("worker-resume.sqlite");
    if !path.try_exists()? {
        return Ok(None);
    }
    let db = storage::read_database(&path)?;
    if !wait {
        db.busy_timeout(std::time::Duration::ZERO)?;
    }
    let table: Option<i64> = db
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type='table' AND name='peer_starts'",
            [],
            |r| r.get(0),
        )
        .optional()?;
    Ok(table.map(|_| db))
}

/// Reservations not yet finished. A ledger that exists but cannot be read stops every starter.
pub(in crate::workspace::worker) fn open(store: &Path) -> Result<Vec<Reservation>> {
    let Some(db) = read_ledger(store, true)? else {
        return Ok(Vec::new());
    };
    let mut statement = db.prepare(&format!("{COLUMNS} WHERE state!='finished'"))?;
    let rows = statement.query_map([], read)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// One row of the peer ledger as evidence: the session name, task, host, the CLI it
/// registered and whether registration completed.
pub(super) struct PeerStart {
    pub name: String,
    pub task: String,
    pub host: String,
    pub agent: Option<String>,
    pub registered: bool,
}

/// Every peer reservation, including finished ones. Every peer start writes this ledger, so
/// a missing file or table means none was recorded. `None` means the ledger cannot be read,
/// so a remote origin is unknown rather than manual. Only a registered or
/// finished row with its CLI is evidence of a start; a reserved row may hide a registration
/// whose ledger update was lost, so it leaves its session's origin unknown.
pub(super) fn evidence(store: &Path) -> Option<Vec<PeerStart>> {
    let Some(db) = read_ledger(store, true).ok()? else {
        return Some(Vec::new());
    };
    let mut statement = db
        .prepare("SELECT name,task,host,agent,state FROM peer_starts")
        .ok()?;
    let rows = statement
        .query_map([], |r| {
            let state: String = r.get(4)?;
            Ok(PeerStart {
                name: r.get(0)?,
                task: r.get(1)?,
                host: r.get(2)?,
                agent: r.get(3)?,
                registered: matches!(state.as_str(), "registered" | "finished"),
            })
        })
        .ok()?;
    rows.collect::<rusqlite::Result<Vec<_>>>().ok()
}

/// The seat reason for a task a peer holds: the worker, host and reservation time.
fn named_row(db: &Connection, name: &str) -> Result<Option<Reservation>> {
    Ok(db
        .query_row(&format!("{COLUMNS} WHERE name=?1"), [name], read)
        .optional()?)
}

struct Controller<'a> {
    root: &'a Path,
    endpoint: &'a str,
    key: PathBuf,
    host: &'a str,
    main: String,
    view: Value,
    settings: seat_settings::Settings,
}

impl Controller<'_> {
    /// A command under the administration key that names main as acting, as `pass` sends it.
    fn administer(&self, key: String, command: Value) -> Result<Value> {
        let request = json!({"key":key,"acting":self.main,"command":command});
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

    fn register(
        &self,
        journal: &Connection,
        name: &str,
        agent: &str,
        provider: &str,
    ) -> Result<Value> {
        let db = ledger(self.root)?;
        let row = named_row(&db, name)?.filter(|r| r.state != "finished");
        let owned = row.as_ref().is_some_and(|r| r.host == self.host);
        let open_rows = open(self.root)?;
        let mine: Vec<_> = open_rows.iter().filter(|r| r.host == self.host).collect();
        let mut missing = Vec::new();
        for other in &mine {
            if retire::task_document(journal, &other.task)?.is_none() {
                missing.push((other.name.clone(), "unknown task document".to_owned()));
            }
        }
        if !missing.is_empty() {
            offers::store_recalls(self.root, self.host, &missing)?;
            return Err("A peer reservation names an unknown task".into());
        }
        if let Some(row) = row.as_ref().filter(|_| owned)
            && retire::live_work(journal, &[self.main.as_str(), name], &row.task)?
        {
            return Err("Another peer session still holds work authority for this task".into());
        }
        if owned
            && mine.iter().any(|other| {
                other.name != name
                    && named(&self.view["sessions"], "id", &json!(other.name))
                        .is_some_and(|s| s["engine"] == agent && s["provider_session"] == provider)
            })
        {
            return Err(
                "A different open reservation on this host already uses this CLI session".into(),
            );
        }
        let session = named(&self.view["sessions"], "id", &json!(name));
        let same =
            session.is_none_or(|s| s["engine"] == agent && s["provider_session"] == provider);
        let thread = row
            .as_ref()
            .and_then(|r| named(&self.view["threads"], "id", &json!(r.task)));
        let routable = thread.is_some_and(|t| match t["session"].as_str() {
            None => true,
            Some(holder) => {
                holder == self.main
                    || holder == name
                    || named(&self.view["sessions"], "id", &json!(holder)).is_none()
            }
        });
        let basis_same = routable
            && row.as_ref().zip(thread).is_some_and(|(r, t)| {
                t["basis"]["task"]["expected"] == r.expected
                    && (t["generation"] == json!(r.generation) || t["session"] == json!(name))
            });
        // Only a complete registration replays; a partial one passes every gate again, so a
        // conversation main moved meanwhile is never taken back.
        let grant = named(&self.view["grants"], "id", &json!(format!("{name}-grant")));
        let cancelled = match &row {
            Some(row) if owned => retire::cancelled(journal, self.root, name, &row.task)?,
            _ => false,
        };
        if rules::peer_hold(
            owned,
            cancelled,
            grant.is_some_and(|g| !g["revoked_at"].is_null()),
        ) {
            return Err("The peer registration is retiring. Keep its window until it exits".into());
        }
        let registered = session.is_some()
            && grant.is_some_and(|g| g["revoked_at"].is_null())
            && thread.is_some_and(|t| t["session"] == json!(name));
        let skipped = self
            .settings
            .skipped_for(self.host)
            .iter()
            .any(|s| s == agent)
            || ac_agents::worker::worker(agent).is_none();
        let act = rules::peer_register(
            owned && same,
            registered,
            self.settings.enabled,
            skipped,
            basis_same,
        );
        let (Some(row), Some(thread)) = (row, thread) else {
            return Ok(
                json!({"act":"refused","name":name,"reason":"No open reservation of this host"}),
            );
        };
        if act == rules::PeerRegister::Refuse {
            return Ok(json!({"act":"refused","name":name,
                "reason":"The seat switch, the CLI skip list, the task or its route changed, or another host holds it"}));
        }
        // Each step the workspace already shows is skipped, so a retry never repeats one.
        if session.is_none() {
            self.administer(
                format!("{name}-register"),
                json!({"operation":"register","session":name,"engine":agent,"provider_session":provider,"label":format!("{name} on {}", self.host)}),
            )?;
        }
        if grant.is_none() {
            let scope = json!({"kind":"target","key":format!("task:{}", row.task)});
            self.administer(
                format!("{name}-grant"),
                json!({"operation":"grant","session":name,"scope":scope,"capabilities":["work"],"source":source(&self.view, &json!(row.task))?,"reason":format!("Started as a worker for this task on {}", self.host)}),
            )?;
        }
        if thread["session"] != json!(name) {
            self.command(
                format!("{name}-assign"),
                json!({"operation":"assign","thread":thread["id"],"generation":row.generation,"expected":row.expected,"session":name,"seat_ready":true,"reason":format!("Started as a worker for this task on {}", self.host)}),
            )?;
        }
        history::save(
            self.root,
            name,
            &json!({"task":row.task,"agent":agent}),
            self.host,
        )?;
        db.execute(
            "UPDATE peer_starts SET state='registered', agent=?2 WHERE name=?1 AND state='reserved'",
            params![name, agent],
        )?;
        let key = credentials::key(self.root, Some(name))?;
        Ok(json!({"act":"registered","name":name,"task":row.task,"key":key}))
    }

    fn trust(&self, name: &str, agent: &str, request: &str) -> Result<Value> {
        let start = request.strip_prefix("acw-").unwrap_or_default();
        if ac_agents::worker::worker(agent).is_none()
            || start.is_empty()
            || !start.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err("A trust request names a known CLI and the start identity".into());
        }
        let db = ledger(self.root)?;
        let row = named_row(&db, name)?
            .filter(|r| r.host == self.host && r.state == "reserved")
            .ok_or("No unregistered reservation of this host")?;
        let files = self.root.join("peer-trust").join(name);
        fs::create_dir_all(&files)?;
        let record = json!({"task":row.task,"agent":agent,"request":request});
        trust_alert::trust_question(self.endpoint, &self.key, name, &files, &record, &self.view)?;
        Ok(json!({"act":"asked","name":name}))
    }

    /// The order of a local release: conversations, grant, task, key, then the reservation.
    fn finish(&self, name: &str, gone: bool) -> Result<Value> {
        let db = ledger(self.root)?;
        let row = named_row(&db, name)?.ok_or("No such reservation")?;
        let owned = row.host == self.host;
        if owned && row.state == "finished" {
            return Ok(json!({"act":"finished","name":name}));
        }
        if !rules::peer_finish(owned, gone) {
            return Err("Only the reserving host finishes, and only after its pane is gone".into());
        }
        reclaim::return_threads(self.endpoint, &self.key, name)?;
        let grant = named(&self.view["grants"], "id", &json!(format!("{name}-grant")));
        if grant.is_some_and(|grant| grant["revoked_at"].is_null()) {
            self.administer(
                format!("{name}-revoke"),
                json!({"operation":"revoke","grant":format!("{name}-grant"),"reason":"The peer worker session ended"}),
            )?;
        }
        reclaim::return_to_ready(self.endpoint, &self.key, name, &json!(row.task))?;
        let path = credentials::path(self.root, Some(name))?;
        if path.exists() {
            fs::remove_file(path)?;
        }
        let _ = fs::remove_dir_all(self.root.join("peer-trust").join(name));
        db.execute(
            "UPDATE peer_starts SET state='finished' WHERE name=?1",
            [name],
        )?;
        Ok(json!({"act":"finished","name":name}))
    }
}

/// Keeps, where the reach reading shows it, how HOST's latest request ended (`request`) or the
/// latest read the controller refused a worker HOST started (`refusal`). Each has its own row,
/// since a tick that is refused for one worker goes on to ask successfully for work.
pub(super) fn note(
    root: &Path,
    host: &str,
    kind: &str,
    problem: Option<&str>,
    reply: Option<&Value>,
) {
    let mut value = json!({"at":super::now(),"ok":problem.is_none(),"problem":problem});
    if let Some(reply) = reply {
        for key in ["act", "reason", "task", "name"] {
            if let Some(field) = reply.get(key) {
                value[key] = field.clone();
            }
        }
    }
    let value = value.to_string();
    let _ = seat::reserved_db(root).and_then(|db| {
        db.execute("INSERT INTO seat_state(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![format!("peer_{kind}_{host}"), value])?;
        Ok(())
    });
}

/// The host that started worker NAME, when the ledger holds it.
pub(super) fn starter(root: &Path, name: &str) -> Option<String> {
    let db = read_ledger(root, true).ok()??;
    named_row(&db, name).ok()?.map(|row| row.host)
}

/// Runs on the controller as the command a peer's SSH key is restricted to, with HOST fixed.
pub(in crate::workspace::worker) fn serve(
    root: &Path,
    endpoint: &str,
    key: &Path,
    host: &str,
) -> Result<Value> {
    let reply = answer(root, endpoint, key, host);
    // Only a machine the controller's reading lists is kept, so a stray HOST leaves no row.
    if super::readings(root).1.contains_key(host) {
        let problem = reply.as_ref().err().map(|e| e.to_string());
        note(
            root,
            host,
            "request",
            problem.as_deref(),
            reply.as_ref().ok(),
        );
        if let Some(text) = offers::recall_refusal(root, host) {
            note(root, host, "refusal", Some(&text), None);
        }
    }
    reply
}

fn answer(root: &Path, endpoint: &str, key: &Path, host: &str) -> Result<Value> {
    // Never wait for a peer to send its request while holding the controller's seat lock.
    let request: Request = input()?;
    let lock = fs::File::create(root.join("worker-seat.lock"))?;
    lock.lock()?;
    let _launch = resume::serialize_launches(root)?;
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    let main = lifecycle::main_session(&db)?.ok_or("No current main")?;
    let key = seat::seat_credential(root, key, &main)
        .ok_or("Use the current main credential on the controller")?;
    // Only selection reads the narrow board. Registration and recovery need full authority records.
    let route = match &request {
        Request::Register { .. } | Request::Trust { .. } | Request::Finish { .. } => "state",
        _ => seat::STATE,
    };
    let controller = Controller {
        root,
        endpoint,
        host,
        view: client::json_call(endpoint, &key, route, None)?,
        settings: seat_settings::settings(&db)?,
        key,
        main,
    };
    match request {
        Request::Discover {
            survey,
            free_slots,
            held,
        } => controller.reserve(&db, &survey, None, free_slots, held.as_deref()),
        Request::Reserve {
            choice,
            survey,
            repositories,
            free_slots,
            held,
        } => controller.reserve(
            &db,
            &survey,
            Some((&choice, &repositories)),
            free_slots,
            held.as_deref(),
        ),
        Request::Register {
            name,
            agent,
            provider_session,
        } => controller.register(&db, &name, &agent, &provider_session),
        Request::Trust {
            name,
            agent,
            request,
        } => controller.trust(&name, &agent, &request),
        Request::Finish { name, gone } => controller.finish(&name, gone),
    }
}
