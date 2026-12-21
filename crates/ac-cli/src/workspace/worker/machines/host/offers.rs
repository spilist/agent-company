//! Discovery is advisory. Only a fresh nomination can consume an attempt.
use super::super::{
    now,
    pull::{on_roster, policy},
};
use super::{
    Connection, Controller, Reservation, Result, Survey, Value, json, ledger, lifecycle, named,
    named_row, open, params, resume, rules, seat, seat_settings,
};
use crate::workspace::worker::{generated, outcome, prompt_tail, repository};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

const TRIGGER: &str = "peer";

fn current_route(db: &Connection, task: &str, generation: i64) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_threads WHERE id=?1 AND generation=?2)",
        params![task, generation],
        |row| row.get(0),
    )?)
}

fn replayable(db: &Connection, row: &Reservation, view: &Value, main: &str) -> Result<bool> {
    let Some(task) = super::retire::task_document(db, &row.task)? else {
        return Ok(false);
    };
    if task.state.phase != crate::journal::generated::Phase::Ready {
        return Ok(false);
    }
    let expected = |field: &str| row.expected[field].as_u64();
    if expected("revision") != Some(task.state.revision)
        || expected("generation") != Some(task.state.generation)
    {
        return Ok(false);
    }
    let Some(thread) = named(&view["threads"], "id", &json!(row.task)) else {
        return Ok(false);
    };
    if super::retire::live_work(db, &[main], &row.task)? {
        return Ok(false);
    }
    Ok(thread["basis"]["task"]["expected"] == row.expected
        && thread["generation"] == json!(row.generation)
        && current_route(db, &row.task, row.generation)?)
}

fn recall_key(host: &str) -> String {
    format!("peer_recalls_{host}")
}
pub(super) fn recalls(root: &Path, host: &str) -> serde_json::Map<String, Value> {
    seat::read_state(root, &recall_key(host))
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}
pub(super) fn store_recalls(root: &Path, host: &str, failures: &[(String, String)]) -> Result<()> {
    let map: serde_json::Map<String, Value> = failures
        .iter()
        .map(|(name, problem)| (name.clone(), json!({"at": now(), "problem": problem})))
        .collect();
    seat::reserved_db(root)?.execute(
        "INSERT INTO seat_state(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![recall_key(host), Value::Object(map).to_string()],
    )?;
    Ok(())
}
pub(super) fn recall_refusal(root: &Path, host: &str) -> Option<String> {
    let map = recalls(root, host);
    let cutoff = now().saturating_sub(120_000);
    let mut keys: Vec<_> = map
        .iter()
        .filter(|(_, value)| value["at"].as_u64().is_some_and(|at| at >= cutoff))
        .map(|(name, _)| name)
        .collect();
    if keys.is_empty() {
        return None;
    }
    keys.sort();
    Some(
        keys.iter()
            .map(|name| {
                let problem = map[*name]["problem"].as_str().unwrap_or("unknown");
                format!("{name}: {problem}")
            })
            .collect::<Vec<_>>()
            .join("; "),
    )
}

impl Controller<'_> {
    /// The reply to a new or replayed reservation. Its skip list adds every CLI this survey cannot
    /// start on its route, so a peer that picks its own CLI never falls back to a default model.
    fn reserved(&self, row: &Reservation, survey: &Survey) -> Result<Value> {
        let slug = repository(&self.view, &json!(row.task))?;
        // Plain CLI names for this host only, so a peer of any version applies them.
        let mut skip = self.settings.skipped_for(self.host);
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

    fn holdings(
        &self,
        db: &Connection,
        held: &[(String, Option<String>)],
        peers: &[Reservation],
        peer_held: Option<&[String]>,
    ) -> Result<Vec<Value>> {
        let mut rows = Vec::new();
        for (name, task) in held {
            let row = peers.iter().find(|r| r.name == *name);
            let entry = task
                .as_ref()
                .and_then(|id| named(&self.view["journal"]["tasks"], "id", &json!(id)));
            let listed = peer_held.map(|list| list.iter().any(|n| n == name));
            let orphan = row.is_some_and(|peer| {
                peer.host == self.host
                    && peer.state == "registered"
                    && peer_held.is_some()
                    && listed == Some(false)
            });
            let confirmed = match row {
                Some(peer) => {
                    peer.state == "registered"
                        && (peer.host != self.host || peer_held.is_none() || listed == Some(true))
                }
                None => db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM seat_starts WHERE name=?1 AND task=?2 AND state='confirmed')",
                    params![name,task], |r| r.get(0)
                )?,
            };
            let phase = rules::peer_phase(
                entry.is_some_and(|t| named(&t["reports"], "actor", &json!(name)).is_some()),
                entry.is_some_and(|t| outcome::active(t, name).is_some()),
                row.is_some_and(|r| r.state == "reserved"),
                confirmed,
                orphan,
            );
            rows.push(json!({"task":task,"owner":name,"host":row.map(|r|r.host.as_str()).unwrap_or("local"),"phase":phase}));
        }
        for hold in self.view["idle_offer"]["held"]
            .as_array()
            .into_iter()
            .flatten()
        {
            // The board also projects starts. Their exact phases are already in rows.
            if matches!(hold["kind"].as_str(), Some("slot" | "peer")) {
                continue;
            }
            rows.push(
                json!({"task":hold["task"],"goal":hold["goal"],"owner":hold["by"],
                "phase":"held","reason":hold["kind"]}),
            );
        }
        Ok(rows)
    }

    pub(super) fn reserve(
        &self,
        journal: &Connection,
        survey: &Survey,
        nomination: Option<(&Value, &[String])>,
        free: usize,
        peer_held: Option<&[String]>,
    ) -> Result<Value> {
        if survey.host != self.host {
            return Err("Peer survey names another host".into());
        }
        if survey.overloaded(now()) {
            return Ok(json!({"act":"idle","reason":"overloaded"}));
        }
        on_roster(&self.view, self.host)?;
        let db = ledger(self.root)?;
        let peers = open(self.root)?;
        let mine: Vec<_> = peers.iter().filter(|r| r.host == self.host).collect();
        let reported = peer_held.map_or(0, |held| held.len());
        let maximum = crate::slots::generated::maximum_slots() as usize;
        if free.saturating_add(reported) > maximum {
            return Ok(json!({"act":"idle","reason":"ineligible"}));
        }
        let held_set: Option<HashSet<&str>> =
            peer_held.map(|list| list.iter().map(String::as_str).collect());
        let known = |row: &Reservation| match &held_set {
            Some(set) => set.contains(row.name.as_str()),
            None => row.state == "registered",
        };
        let mut unknown: Vec<_> = mine
            .iter()
            .copied()
            .filter(|r| r.state == "reserved" && !known(r))
            .collect();
        unknown.sort_by_key(|r| (r.reserved_at, r.name.clone()));
        let missing: Vec<_> = {
            let mut list = Vec::new();
            for row in &mine {
                if super::retire::task_document(journal, &row.task)?.is_none() {
                    list.push((row.name.clone(), "unknown task document".to_owned()));
                }
            }
            list
        };
        if !missing.is_empty() {
            store_recalls(self.root, self.host, &missing)?;
            return Err("A peer reservation names an unknown task".into());
        }
        let mut failures = BTreeMap::new();
        for row in &mine {
            if row.state == "registered"
                && let Err(error) = self.recall(journal, row)
            {
                failures.insert(row.name.clone(), error.to_string());
            }
        }
        let mut failed: Vec<_> = failures.into_iter().collect();
        // Keep journal writers out through the ledger insert. Never call the
        // workspace service under this lock. The seat lock pins the ledger.
        let mut writer = crate::storage::database(&self.root.join("journal.sqlite3"))?;
        let guard = writer.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let journal = &*guard;
        for row in &mine {
            if super::retire::task_document(journal, &row.task)?.is_none() {
                let list = [(row.name.clone(), "unknown task document".to_owned())];
                store_recalls(self.root, self.host, &list)?;
                return Err("A peer reservation names an unknown task".into());
            }
        }
        let mut stale_rows = Vec::new();
        let mut valid = Vec::new();
        for row in unknown {
            if journal.query_row(
                "SELECT EXISTS(SELECT 1 FROM workspace_sessions WHERE id=?1)",
                [&row.name],
                |r| r.get::<_, bool>(0),
            )? {
                failed.push((
                    row.name.clone(),
                    "Registration was interrupted. Confirm the slot is vacant before finishing on the host.".into(),
                ));
                continue;
            }
            if replayable(journal, row, &self.view, &self.main)? {
                valid.push(row);
            } else {
                stale_rows.push(row.name.clone());
            }
        }
        store_recalls(self.root, self.host, &failed)?;
        unknown = valid;
        for name in &stale_rows {
            db.execute(
                "UPDATE peer_starts SET state='finished' WHERE name=?1 AND state='reserved'",
                [name],
            )?;
        }
        let unheld = mine
            .iter()
            .filter(|r| !stale_rows.contains(&r.name) && !known(r))
            .count();
        let fresh = mine.len().saturating_sub(stale_rows.len()) < maximum
            && rules::peer_room(unheld as u64, free as u64);
        let held = resume::held_all(self.root)?;
        let admission = |landing, mapped| -> Result<Option<Value>> {
            let time = now();
            let checked = survey.checked_at;
            let current =
                rules::offer_current(time.saturating_sub(checked), checked.saturating_sub(time));
            let skipped = self.settings.skipped_for(self.host);
            let fit = survey
                .agents
                .iter()
                .any(|(agent, reading)| reading.fit(agent, skipped.contains(agent), current, time));
            let start = generated::seat_act(self.settings.enabled, landing, free > 0, true)
                == generated::SeatAct::Start
                && rules::peer_start(current, fit, mapped, free > 0)
                && self.settings == seat_settings::settings(journal)?
                && lifecycle::main_session(journal)?.as_ref() == Some(&self.main);
            Ok((!start)
                .then(|| json!({"act":"idle","reason":"ineligible","current":current,"fit":fit})))
        };
        let (candidates, landing) = seat::available(&self.view, &self.main, journal)?;
        let pulled = policy(self.root)?;
        let replay = unknown.into_iter().find(|row| {
            candidates.contains(&row.task)
                && !pulled.tasks.contains_key(&row.task)
                && named(&self.view["journal"]["tasks"], "id", &json!(row.task))
                    .is_some_and(|task| survey.platform_fits(task))
        });
        match rules::peer_reserve(replay.is_some(), free > 0, fresh, nomination.is_some()) {
            rules::PeerReserve::Stale => return Ok(json!({"act":"idle","reason":"stale"})),
            rules::PeerReserve::Replay => {
                if let Some(wait) = admission(landing, true)? {
                    return Ok(wait);
                }
                return self.reserved(replay.ok_or("No reserved row")?, survey);
            }
            rules::PeerReserve::Full => {
                let holdings = self.holdings(&db, &held, &peers, peer_held)?;
                let reason = if holdings.is_empty() { "full" } else { "held" };
                return Ok(json!({"act":"idle","reason":reason,"held":holdings}));
            }
            rules::PeerReserve::Fresh => {}
        }
        let mut offers = Vec::new();
        let (mut backoff, mut exhausted, mut manual) = (false, false, false);
        for task in candidates {
            if nomination.is_some_and(|(c, _)| c["task"] != task) {
                continue;
            }
            if pulled.tasks.contains_key(&task) {
                manual = true;
                continue;
            }
            if resume::already_held(&held, &task, true) {
                continue;
            }
            if super::retire::live_work(journal, &[self.main.as_str()], &task)? {
                continue;
            }
            let thread =
                named(&self.view["threads"], "id", &json!(task)).ok_or("No task conversation")?;
            let route = thread["generation"]
                .as_i64()
                .ok_or("Conversation has no generation")?;
            if !current_route(journal, &task, route)? {
                continue;
            }
            let entry =
                named(&self.view["journal"]["tasks"], "id", &json!(task)).ok_or("No task")?;
            if !survey.platform_fits(entry) {
                continue;
            }
            let basis = crate::workspace::worker::seat_policy::attempt_basis(entry);
            if resume::pending_deadline(self.root, &task, basis, TRIGGER)?.is_some() {
                backoff = true;
                continue;
            }
            let Some((last, _)) = resume::next_attempt(&db, &task, basis, TRIGGER)? else {
                exhausted = true;
                continue;
            };
            let slug = repository(&self.view, &json!(task))?;
            let candidate = json!({"task":task,"goal":entry["mission"],"repository":slug,
                "expected":thread["basis"]["task"]["expected"],"route":thread["generation"],
                "seat":self.settings.version,"last":last,
                "commit":crate::workspace::worker::seat_policy::report_commit(entry)});
            let Some((choice, repositories)) = nomination else {
                offers.push(candidate);
                continue;
            };
            if *choice != candidate {
                break;
            }
            if let Some(wait) = admission(landing, repositories.contains(&slug))? {
                return Ok(wait);
            }
            let generation = entry["state"]["generation"]
                .as_u64()
                .ok_or("No task generation")?;
            let expected = candidate["expected"].to_string();
            let Some(name) = resume::reserve(
                self.root,
                &task,
                basis,
                TRIGGER,
                generation,
                &self.view["sessions"],
            )?
            else {
                break;
            };
            db.execute(
                "INSERT INTO peer_starts(name,task,host,expected,generation,reserved_at,agent,state) VALUES(?1,?2,?3,?4,?5,unixepoch('now'),NULL,'reserved')",
                params![name, task, self.host, expected, route],
            )?;
            let row = named_row(&db, &name)?.ok_or("The reservation was not recorded")?;
            return self.reserved(&row, survey);
        }
        if nomination.is_some() {
            return Ok(json!({"act":"idle","reason":"stale"}));
        }
        let holdings = self.holdings(&db, &held, &peers, peer_held)?;
        if generated::seat_act(self.settings.enabled, landing, free > 0, !offers.is_empty())
            != generated::SeatAct::Start
        {
            let why = rules::peer_idle(
                self.settings.enabled,
                landing,
                free > 0,
                backoff,
                !holdings.is_empty(),
                exhausted,
                manual,
            );
            return Ok(json!({"act":"idle","reason":why,"held":holdings}));
        }
        Ok(json!({"act":"offers","offers":offers,"held":holdings}))
    }
}
