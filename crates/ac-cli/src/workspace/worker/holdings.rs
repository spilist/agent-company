//! Which start holds ready work: the local slots and open peer reservations every starter
//! checks (`resume::already_held`), read once so the seat loop, the goal rows and the idle offer
//! give the same holder, grounds and next action.
use super::machines::host::{Reservation, open};
use super::{Result, resume, window};
use crate::journal::{Journal, generated::Phase};
use crate::slots;
use crate::workspace::board::StartHold;
use serde_json::Value;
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
        found.push(SlotHolder {
            owner: owner.to_owned(),
            task: record
                .as_ref()
                .and_then(|r| r["task"].as_str().map(str::to_owned)),
            started: record.as_ref().and_then(|r| r["started"].as_i64()),
            slot: slot["slot"].as_u64().unwrap_or_default(),
        });
    }
    Ok(found)
}

/// What starters read, waiting for a slot claim in progress.
pub(super) fn locked(store: &Path) -> Result<Holdings> {
    Holdings::read(store, slot_holders(&slots::list()?)?)
}

/// What a board's validator reads of the slots: the record, whose generations only grow, and each
/// held slot's worker record, which names its task and start time.
fn attempts_db(store: &Path) -> Option<rusqlite::Connection> {
    let db = super::seat::read_db(store)?;
    let _ = db.busy_timeout(std::time::Duration::from_secs(5));
    Some(db)
}

pub(super) fn tag(root: &Path) -> (Option<String>, Vec<Option<String>>, String) {
    let digest = |bytes: Vec<u8>| crate::storage::digest(&bytes);
    let records = slots::peek().map_or_else(
        |_| Vec::new(),
        |list| {
            let held = list["slots"].as_array().into_iter().flatten();
            held.filter_map(|slot| slot["owner"].as_str().and(slot["tree"].as_str()))
                .map(|tree| {
                    let control = window::control(Path::new(tree)).ok()?;
                    fs::read(control.join("worker.json")).ok().map(digest)
                })
                .collect()
        },
    );
    let attempts = attempts_db(root).map_or_else(String::new, |db| {
        db.prepare("SELECT task,report,trigger,last,count FROM attempts ORDER BY task")
            .and_then(|mut statement| {
                statement
                    .query_map([], |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, String>(2)?,
                            row.get::<_, String>(3)?,
                            row.get::<_, i64>(4)?,
                        ))
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .ok()
            .map(|rows| digest(serde_json::to_vec(&rows).unwrap_or_default()))
            .unwrap_or_default()
    });
    (slots::stamp().map(digest), records, attempts)
}

pub(crate) fn exhausted(
    store: &Path,
    journal: &Journal,
) -> std::collections::BTreeMap<String, String> {
    let Some(db) = attempts_db(store) else {
        return Default::default();
    };
    journal
        .tasks
        .iter()
        .filter(|task| task.state.phase == Phase::Ready)
        .filter_map(|task| {
            let basis = super::seat_policy::attempt_basis_task(task);
            matches!(
                super::resume::next_attempt(&db, &task.id, basis, super::seat::TRIGGER),
                Ok(None)
            )
            .then(|| {
                (
                    task.id.clone(),
                    format!("restart limit reached · {}", task.id),
                )
            })
        })
        .collect()
}

/// Why each ready task is not offered, read once for a board from the slot record as last
/// saved, so it never waits for a claim preparing its tree: the hold a new start would find, or,
/// when the ledgers cannot be read, that each is unread.
pub(crate) fn starts(store: &Path, journal: &Journal) -> HashMap<String, StartHold> {
    let ready = journal
        .tasks
        .iter()
        .filter(|task| task.state.phase == Phase::Ready);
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

    /// The holder `resume::already_held` finds for an automatic start of `task`, with the
    /// grounds the seat loop records and the board shows, and who can move it next.
    pub(crate) fn of(&self, task: &str) -> Option<StartHold> {
        let owner = resume::holder(&self.held, task, true)?;
        let since = |at: Option<i64>| {
            at.map_or(String::new(), |at| {
                format!(" since {} UTC", resume::until_text(at))
            })
        };
        let (kind, who, next) = match self.peers.iter().find(|row| row.name == owner) {
            Some(peer) => (
                "peer",
                format!("{owner} on {}{}", peer.host, since(Some(peer.reserved_at))),
                format!(
                    "{owner} on {} takes it, or its reservation finishes",
                    peer.host
                ),
            ),
            None => {
                let slot = self.slots.iter().find(|slot| slot.owner == owner);
                let number = slot.map_or(0, |slot| slot.slot);
                (
                    "slot",
                    format!(
                        "{owner} in slot {number}{}",
                        since(slot.and_then(|slot| slot.started))
                    ),
                    format!("{owner} takes it, or main releases slot {number}"),
                )
            }
        };
        Some(StartHold {
            kind,
            by: owner.to_owned(),
            grounds: format!("{kind}_held {task}: {who}"),
            who,
            next,
        })
    }
}
