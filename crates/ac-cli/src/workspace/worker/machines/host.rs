//! A peer with no session asks the controller, through one command bound to its host, to reserve
//! ready work, register the CLI it started, raise a trust dialog and finish. The main key never
//! leaves the controller; the peer receives one session key with work on one task.
use super::{
    Result, Survey, history, now, peer,
    pull::{input, on_roster, policy},
    rules, seat,
};
use crate::{
    storage,
    workspace::{
        client, credentials, lifecycle,
        worker::{
            generated, named, prompt_tail, reclaim, repository, resume, seat_settings, source,
            trust_alert,
        },
    },
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};

const TRIGGER: &str = "peer";
const TABLE: &str = "CREATE TABLE IF NOT EXISTS peer_starts(name TEXT PRIMARY KEY, task TEXT NOT NULL, host TEXT NOT NULL, expected TEXT NOT NULL, generation INTEGER NOT NULL, reserved_at INTEGER NOT NULL, agent TEXT, state TEXT NOT NULL CHECK(state IN ('reserved','registered','finished'))) STRICT;";

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(in crate::workspace::worker) enum Request {
    Reserve {
        survey: Survey,
        repositories: Vec<String>,
        free_slots: usize,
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

fn read_ledger(store: &Path) -> Result<Option<Connection>> {
    let path = store.join("worker-resume.sqlite");
    if !path.exists() {
        return Ok(None);
    }
    let db = storage::read_database(&path)?;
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
    let Some(db) = read_ledger(store)? else {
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
    let Some(db) = read_ledger(store).ok()? else {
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
pub(in crate::workspace::worker) fn held_reason(store: &Path, task: &str) -> Option<String> {
    let peer = open(store).ok()?.into_iter().find(|r| r.task == task)?;
    let since = resume::until_text(peer.reserved_at);
    Some(format!(
        "peer_held {task}: {} on {} since {since}",
        peer.name, peer.host
    ))
}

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

    /// The reply to a new or replayed reservation. Its skip list adds every CLI this survey cannot
    /// start on its route, so a peer that picks its own CLI never falls back to a default model.
    fn reserved(&self, row: &Reservation, survey: &Survey) -> Result<Value> {
        let slug = repository(&self.view, &json!(row.task))?;
        let mut skip = self.settings.skip.clone();
        for agent in survey.unrouted() {
            if !skip.contains(&agent) {
                skip.push(agent);
            }
        }
        Ok(
            json!({"act":"reserved","name":row.name,"task":row.task,"repository":slug,
            "skip":skip,"tail":prompt_tail(&self.view, &row.task, &slug, None)}),
        )
    }

    fn reserve(
        &self,
        journal: &Connection,
        survey: &Survey,
        repositories: &[String],
        free: usize,
    ) -> Result<Value> {
        if survey.host != self.host {
            return Err("Peer survey names another host".into());
        }
        on_roster(&self.view, self.host)?;
        let db = ledger(self.root)?;
        let mine: Vec<Reservation> = open(self.root)?
            .into_iter()
            .filter(|r| r.host == self.host)
            .collect();
        let reserved = mine.iter().find(|r| r.state == "reserved");
        // A replay needs no journal read, so a lost reply is recovered whatever the tasks hold.
        let mut occupying = None;
        for row in mine.iter().filter(|_| reserved.is_none()) {
            let registered = row.state != "reserved";
            let reported =
                peer::reported(peer::task_document(journal, &row.task)?.as_ref(), &row.name);
            if rules::peer_occupies(registered, reported) {
                occupying = Some(row);
                break;
            }
        }
        // A lost reply is recovered by asking again; a worker that reported only retires, so it
        // keeps its peer slot but leaves the host to the next reservation.
        match rules::peer_reserve(reserved.is_some(), occupying.is_some()) {
            rules::PeerReserve::Replay => {
                return self.reserved(reserved.ok_or("No reserved row")?, survey);
            }
            rules::PeerReserve::Busy => {
                let row = occupying.ok_or("No occupying row")?;
                return Ok(json!({"act":"busy","name":row.name,"task":row.task}));
            }
            rules::PeerReserve::Fresh => {}
        }
        let unoccupied = occupying.is_none();
        let pulled = policy(self.root)?;
        let held = resume::held_all(self.root)?;
        let (mut candidates, landing) = seat::available(&self.view, &self.main, journal)?;
        candidates
            .retain(|t| !pulled.tasks.contains_key(t) && !resume::already_held(&held, t, true));
        let act = generated::seat_act(
            self.settings.enabled,
            landing,
            free > 0,
            !candidates.is_empty(),
        );
        if act != generated::SeatAct::Start {
            return Ok(json!({"act":"idle","enabled":self.settings.enabled,"free_slots":free}));
        }
        let time = now();
        let checked = survey.checked_at;
        let current =
            rules::offer_current(time.saturating_sub(checked), checked.saturating_sub(time));
        let fit = survey.agents.iter().any(|(agent, reading)| {
            reading.fit(agent, self.settings.skip.contains(agent), current, time)
        });
        for task in candidates {
            let mapped = repositories.contains(&repository(&self.view, &json!(task))?);
            if !rules::peer_start(current, fit, mapped, unoccupied) {
                continue;
            }
            let thread =
                named(&self.view["threads"], "id", &json!(task)).ok_or("No task conversation")?;
            let entry =
                named(&self.view["journal"]["tasks"], "id", &json!(task)).ok_or("No task")?;
            let generation = entry["state"]["generation"].as_u64().unwrap_or(1);
            let basis = entry["latest_report"].as_str().unwrap_or_default();
            if !resume::due(self.root, &task, basis, TRIGGER)? {
                continue;
            }
            let reserved = resume::reserve(
                self.root,
                &task,
                basis,
                TRIGGER,
                generation,
                &self.view["sessions"],
            )?;
            let Some(name) = reserved else { continue };
            let expected = thread["basis"]["task"]["expected"].to_string();
            // Any later move of the conversation, even back to main, changes its generation.
            let route = thread["generation"]
                .as_i64()
                .ok_or("Conversation has no generation")?;
            db.execute(
                "INSERT INTO peer_starts(name,task,host,expected,generation,reserved_at,agent,state) VALUES(?1,?2,?3,?4,?5,unixepoch('now'),NULL,'reserved')",
                params![name, task, self.host, expected, route],
            )?;
            let row = named_row(&db, &name)?.ok_or("The reservation was not recorded")?;
            return self.reserved(&row, survey);
        }
        Ok(json!({"act":"idle","enabled":true,"fit":fit,"current":current}))
    }

    fn register(&self, name: &str, agent: &str, provider: &str) -> Result<Value> {
        let db = ledger(self.root)?;
        let row = named_row(&db, name)?.filter(|r| r.state != "finished");
        let owned = row.as_ref().is_some_and(|r| r.host == self.host);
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
        let registered = session.is_some()
            && grant.is_some_and(|g| g["revoked_at"].is_null())
            && thread.is_some_and(|t| t["session"] == json!(name));
        let skipped = self.settings.skip.iter().any(|s| s == agent)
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
        db.execute(
            "UPDATE peer_starts SET state='registered', agent=?2 WHERE name=?1 AND state='reserved'",
            params![name, agent],
        )?;
        if let Err(error) = history::save(
            self.root,
            name,
            &json!({"task":row.task,"agent":agent}),
            self.host,
        ) {
            eprintln!("Registered, but machine attribution failed: {error}");
        }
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

/// Runs on the controller as the command a peer's SSH key is restricted to, with HOST fixed.
pub(in crate::workspace::worker) fn serve(
    root: &Path,
    endpoint: &str,
    key: &Path,
    host: &str,
) -> Result<Value> {
    // Never wait for a peer to send its request while holding the controller's seat lock.
    let request: Request = input()?;
    let lock = fs::File::create(root.join("worker-seat.lock"))?;
    lock.lock()?;
    let _launch = resume::serialize_launches(root)?;
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    let main = lifecycle::main_session(&db)?.ok_or("No current main")?;
    let key = seat::seat_credential(root, key, &main)
        .ok_or("Use the current main credential on the controller")?;
    let controller = Controller {
        root,
        endpoint,
        host,
        view: client::json_call(endpoint, &key, "state", None)?,
        settings: seat_settings::settings(&db)?,
        key,
        main,
    };
    match request {
        Request::Reserve {
            survey,
            repositories,
            free_slots,
        } => controller.reserve(&db, &survey, &repositories, free_slots),
        Request::Register {
            name,
            agent,
            provider_session,
        } => controller.register(&name, &agent, &provider_session),
        Request::Trust {
            name,
            agent,
            request,
        } => controller.trust(&name, &agent, &request),
        Request::Finish { name, gone } => controller.finish(&name, gone),
    }
}
