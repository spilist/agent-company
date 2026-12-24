//! Which start holds ready work: the local slots and open peer reservations every starter
//! checks (`resume::already_held`), read once so the seat loop, the goal rows and the idle offer
//! give the same holder, grounds and next action.
use super::machines::host::{Reservation, open};
use super::{Result, cron_recovery, resume, window};
use crate::journal::{Journal, generated::Phase, prerequisites};
use crate::slots;
use crate::workspace::board::StartHold;
use serde_json::{Value, json};
use std::{collections::HashMap, fs, path::Path};

/// One held local slot: its owner, the task and start time its worker record names, and its number.
pub(super) struct SlotHolder {
    pub owner: String,
    pub task: Option<String>,
    pub started: Option<i64>,
    pub slot: u64,
}

pub(super) fn slot_holders(list: &Value) -> Result<Vec<SlotHolder>> {
    let mut found = Vec::new();
    for slot in list["slots"].as_array().into_iter().flatten() {
        let (Some(owner), Some(tree)) = (slot["owner"].as_str(), slot["tree"].as_str()) else {
            continue;
        };
        let record = fs::read(window::control(Path::new(tree))?.join("worker.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
        let window = record.as_ref().and_then(|r| r["task"].as_str());
        let mut tasks: Vec<_> = cron_recovery::named(slot).into_iter().map(Some).collect();
        if tasks.is_empty() {
            tasks.push(window.map(str::to_owned));
        }
        found.extend(tasks.into_iter().map(|task| SlotHolder {
            owner: owner.to_owned(),
            task,
            started: record.as_ref().and_then(|r| r["started"].as_i64()),
            slot: slot["slot"].as_u64().unwrap_or_default(),
        }));
    }
    Ok(found)
}

/// What starters read, waiting for a slot claim in progress.
pub(super) fn locked(store: &Path) -> Result<Holdings> {
    Holdings::read(store, slot_holders(&slots::list()?)?)
}

pub(super) fn saved(store: &Path) -> Result<Holdings> {
    Holdings::read(store, slot_holders(&slots::peek()?)?)
}

fn attempts_db(store: &Path) -> Option<rusqlite::Connection> {
    let db = super::seat::read_db(store)?;
    let _ = db.busy_timeout(std::time::Duration::from_secs(5));
    Some(db)
}

fn ledger_tag(db: &rusqlite::Connection, now: i64) -> String {
    let rows = |sql: &str| db.query_row(sql, [now], |r| r.get::<_, String>(0)).ok();
    let attempts = db.query_row("SELECT json_group_array(json_array(task,report,trigger,last,count) ORDER BY task) FROM attempts", [], |r| r.get::<_, String>(0)).ok();
    let waits = rows(
        "SELECT json_group_array(json_array(task,report,deadline) ORDER BY task) FROM start_waits WHERE deadline>?1",
    );
    crate::storage::digest(&serde_json::to_vec(&(attempts, waits)).unwrap_or_default())
}

fn records() -> Vec<Option<String>> {
    let digest = |bytes: Vec<u8>| crate::storage::digest(&bytes);
    slots::peek().map_or_else(
        |_| Vec::new(),
        |list| {
            let held = list["slots"].as_array().into_iter().flatten();
            held.filter_map(|slot| Some((slot, slot["owner"].as_str().and(slot["tree"].as_str())?)))
                .map(|(slot, tree)| {
                    let control = window::control(Path::new(tree)).ok()?;
                    let window = fs::read(control.join("worker.json")).ok();
                    let seen = (window, cron_recovery::named(slot));
                    serde_json::to_vec(&seen).ok().map(digest)
                })
                .collect()
        },
    )
}

pub(crate) fn beside_store(store: &Path) -> String {
    let ledger = attempts_db(store).map(|db| {
        [
            "SELECT json_group_array(json_array(task,report,trigger,last,count)) FROM attempts",
            "SELECT json_group_array(json_array(task,report,trigger,deadline)) FROM start_waits",
            "SELECT json_group_array(json_array(name,task,host,generation,state)) FROM peer_starts",
        ]
        .map(|sql| db.query_row(sql, [], |r| r.get::<_, String>(0)).ok())
    });
    let mut marks = super::sweep::retained_names(store);
    marks.sort();
    let seen = (slots::stamp(), records(), ledger, marks);
    crate::storage::digest(&serde_json::to_vec(&seen).unwrap_or_default())
}

/// What a board's validator reads of the slots: the record, whose generations only grow, and each
/// held slot's worker record, which names its task and start time.
pub(super) fn tag(root: &Path) -> (Option<String>, Vec<Option<String>>, String) {
    let digest = |bytes: Vec<u8>| crate::storage::digest(&bytes);
    let records = records();
    let ledger = attempts_db(root).map_or_else(String::new, |db| {
        ledger_tag(&db, time::OffsetDateTime::now_utc().unix_timestamp())
    });
    (slots::stamp().map(digest), records, ledger)
}

#[test]
fn ledger_tag_expires_waits_without_a_write() {
    let db = rusqlite::Connection::open_in_memory().unwrap();
    db.execute_batch(
        "CREATE TABLE start_waits(task,report,trigger,deadline);
        INSERT INTO start_waits VALUES('a','','seat',10),('every task','','machine',11);",
    )
    .unwrap();
    assert_ne!(ledger_tag(&db, 9), ledger_tag(&db, 10));
    assert_ne!(ledger_tag(&db, 10), ledger_tag(&db, 11));
    assert_eq!(ledger_tag(&db, 11), ledger_tag(&db, 12));
}

pub(crate) fn blockers(
    store: &Path,
    journal: &Journal,
) -> std::collections::BTreeMap<String, String> {
    if !store.join("worker-resume.sqlite").exists() {
        return Default::default();
    }
    let db = attempts_db(store);
    journal
        .tasks
        .iter()
        .filter(|task| task.state.phase == Phase::Ready)
        .filter_map(|task| {
            let read = db.as_ref().ok_or_else(|| "Unread ledger".into());
            let reason = read.and_then(|db| blocker(db, task)).unwrap_or_else(|_| {
                let unknown = crate::workspace::board::UNKNOWN;
                Some(format!(
                    "{unknown}the record of start attempts cannot be read"
                ))
            });
            Some((task.id.clone(), reason?))
        })
        .collect()
}

pub(crate) fn shared(reason: &str) -> bool {
    reason.contains(&format!(" · {} after: ", resume::EVERY_TASK[0]))
}

fn blocker(
    db: &rusqlite::Connection,
    task: &crate::journal::types::Task,
) -> Result<Option<String>> {
    let judged = json!({"latest_report": task.latest_report, "assessments": task.assessments});
    let basis = super::seat_policy::attempt_basis(&judged);
    let trigger = super::seat::TRIGGER;
    if db.table_exists(None, "attempts")?
        && resume::next_attempt(db, &task.id, basis, trigger)?.is_none()
    {
        return Ok(Some(format!("restart limit reached · {}", task.id)));
    }
    for start in [[&task.id, basis, trigger], resume::EVERY_TASK] {
        if let Some((_, reason)) = resume::waiting(db, start)? {
            return Ok(Some(reason));
        }
    }
    Ok(None)
}

/// Why each ready task is not offered, read once for a board from the slot record as last
/// saved, so it never waits for a claim preparing its tree: the hold a new start would find, or,
/// when the ledgers cannot be read, that each is unread.
pub(crate) fn starts(store: &Path, journal: &Journal) -> HashMap<String, StartHold> {
    let ready = journal.tasks.iter().filter(|task| {
        task.state.phase == Phase::Ready
            || prerequisites::released(task, prerequisites::among(&journal.tasks))
    });
    let read = slots::peek().and_then(|list| Holdings::read(store, slot_holders(&list)?));
    match read {
        Ok(holdings) => ready
            .filter_map(|task| Some((task.id.clone(), holdings.of(&task.id)?)))
            .collect(),
        Err(error) => ready
            .map(|task| (task.id.clone(), StartHold::unread(&error.to_string())))
            .collect(),
    }
}

/// Every start holding one reading sees, as `resume::held_all` reads it: the local slots and
/// the open peer reservations, with where each one holds.
pub(crate) struct Holdings {
    held: Vec<(String, Option<String>)>,
    slots: Vec<SlotHolder>,
    peers: Vec<Reservation>,
}

impl Holdings {
    pub(super) fn read(store: &Path, slots: Vec<SlotHolder>) -> Result<Self> {
        let peers = open(store)?;
        let held = slots
            .iter()
            .map(|slot| (slot.owner.clone(), slot.task.clone()))
            .chain(
                peers
                    .iter()
                    .map(|row| (row.name.clone(), Some(row.task.clone()))),
            )
            .collect();
        Ok(Self { held, slots, peers })
    }

    pub(super) fn into_held(self) -> Vec<(String, Option<String>)> {
        self.held
    }

    pub(super) fn into_held_since(self) -> Vec<(String, Option<String>, Option<i64>)> {
        let slots = self.slots;
        let peers = self.peers;
        self.held
            .into_iter()
            .map(|(owner, task)| {
                let since = peers
                    .iter()
                    .find(|row| row.name == owner)
                    .map(|row| row.reserved_at)
                    .or_else(|| {
                        slots
                            .iter()
                            .find(|slot| slot.owner == owner)
                            .and_then(|slot| slot.started)
                    });
                (owner, task, since)
            })
            .collect()
    }

    /// The holder `resume::already_held` finds for an automatic start of `task`, with the
    /// grounds the seat loop records and the board shows, and who can move it next.
    pub(crate) fn of(&self, task: &str) -> Option<StartHold> {
        let owner = resume::holder(&self.held, task, true)?;
        let since = |at: Option<i64>| {
            at.map_or(String::new(), |at| {
                format!(" since {} UTC", resume::until_text(at))
            })
        };
        let (kind, at, who, next) = match self.peers.iter().find(|row| row.name == owner) {
            Some(peer) => (
                "peer",
                Some(peer.reserved_at),
                format!("{owner} on {}{}", peer.host, since(Some(peer.reserved_at))),
                format!(
                    "{owner} on {} takes it, or its reservation finishes",
                    peer.host
                ),
            ),
            None => {
                let slot = self.slots.iter().find(|slot| slot.owner == owner);
                let number = slot.map_or(0, |slot| slot.slot);
                let at = slot.and_then(|slot| slot.started);
                (
                    "slot",
                    at,
                    format!("{owner} in slot {number}{}", since(at)),
                    format!("{owner} takes it, or main releases slot {number}"),
                )
            }
        };
        Some(StartHold {
            since: at.and_then(crate::workspace::task_time::stamp),
            kind,
            by: owner.to_owned(),
            grounds: format!("{kind}_held {task}: {who}"),
            who,
            next,
        })
    }
}
