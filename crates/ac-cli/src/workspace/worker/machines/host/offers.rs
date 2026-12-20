//! Discovery is advisory. Only a fresh nomination can consume an attempt.
use super::super::{
    now,
    pull::{on_roster, policy},
};
use super::{
    Connection, Controller, Reservation, Result, Survey, Value, json, ledger, lifecycle, named,
    named_row, open, params, resume, rules, seat, seat_settings,
};
use crate::workspace::worker::{generated, outcome, prompt_tail, repository, selection};

const TRIGGER: &str = "peer";

impl Controller<'_> {
    /// The reply to a new or replayed reservation. Its skip list adds every CLI this survey cannot
    /// start on its route, so a peer that picks its own CLI never falls back to a default model.
    fn reserved(&self, view: &Value, row: &Reservation, survey: &Survey) -> Result<Value> {
        let slug = repository(view, &json!(row.task))?;
        // Plain CLI names for this host only, so a peer of any version applies them.
        let mut skip = self.settings.skipped_for(self.host);
        for agent in survey.unrouted() {
            if !skip.contains(&agent) {
                skip.push(agent);
            }
        }
        Ok(
            json!({"act":"reserved","name":row.name,"task":row.task,"repository":slug,
            "skip":skip,"tail":prompt_tail(view, &row.task, &slug, None),
            "grounds":selection::offer_grounds(view, &row.task)}),
        )
    }

    fn holdings(
        &self,
        view: &Value,
        db: &Connection,
        held: &[(String, Option<String>)],
        peers: &[Reservation],
    ) -> Result<Vec<Value>> {
        let mut rows = Vec::new();
        for (name, task) in held {
            let row = peers.iter().find(|r| r.name == *name);
            let entry = task
                .as_ref()
                .and_then(|id| named(&view["journal"]["tasks"], "id", &json!(id)));
            let confirmed = match row {
                Some(peer) => peer.state == "registered",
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
            );
            rows.push(json!({"task":task,"owner":name,"host":row.map(|r|r.host.as_str()).unwrap_or("local"),"phase":phase}));
        }
        for hold in view["idle_offer"]["held"].as_array().into_iter().flatten() {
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
        let reserved = mine.iter().find(|r| r.state == "reserved");
        for row in &mine {
            if row.state == "registered" {
                self.recall(journal, row)?;
            }
        }
        // Keep journal writers out through the ledger insert. Never call the
        // workspace service under this lock. The seat lock pins the ledger.
        let mut writer = crate::storage::database(&self.root.join("journal.sqlite3"))?;
        let guard = writer.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let journal = &*guard;
        let fresh = crate::workspace::store::seat_view_in(self.root, journal, &self.main)?;
        let view = &fresh;
        let mut occupying = None;
        for row in &mine {
            if row.state == "registered" && super::retire::occupies(journal, row)? {
                occupying = Some(row);
                break;
            }
        }
        match rules::peer_reserve(
            reserved.is_some(),
            occupying.is_some(),
            nomination.is_some(),
        ) {
            rules::PeerReserve::Stale => return Ok(json!({"act":"idle","reason":"stale"})),
            rules::PeerReserve::Replay => {
                return self.reserved(view, reserved.ok_or("No reserved row")?, survey);
            }
            rules::PeerReserve::Busy => {
                let row = occupying.ok_or("No occupying row")?;
                return Ok(json!({"act":"busy","name":row.name,"task":row.task}));
            }
            rules::PeerReserve::Fresh => {}
        }
        let (candidates, landing) = seat::available(view, &self.main, journal)?;
        let held = resume::held_all(self.root)?;
        let mut offers = Vec::new();
        let mut blocked: Vec<Value> = selection::compact_blocked(view);
        let pulled = policy(self.root)?;
        let (mut backoff, mut exhausted, mut manual) = (false, false, false);
        for task in candidates {
            if nomination.is_some_and(|(c, _)| c["task"] != task) {
                continue;
            }
            if pulled.tasks.contains_key(&task) {
                manual = true;
                blocked.push(json!({"task":task,"blocked":[{"code":"manual","detail":"reserved for peer pull policy"}]}));
                continue;
            }
            if resume::already_held(&held, &task, true) {
                blocked.push(json!({"task":task,"blocked":[{"code":"already_held","detail":"this snapshot already holds a slot for the task"}]}));
                continue;
            }
            let thread =
                named(&view["threads"], "id", &json!(task)).ok_or("No task conversation")?;
            let entry = named(&view["journal"]["tasks"], "id", &json!(task)).ok_or("No task")?;
            let basis = entry["latest_report"].as_str().unwrap_or_default();
            if resume::pending_deadline(self.root, &task, basis, TRIGGER)?.is_some() {
                backoff = true;
                blocked.push(json!({"task":task,"blocked":[{"code":"backoff","detail":"waiting before retrying this exact basis"}]}));
                continue;
            }
            let Some((last, _)) = resume::next_attempt(&db, &task, basis, TRIGGER)? else {
                exhausted = true;
                blocked.push(json!({"task":task,"blocked":[{"code":"exhausted","detail":"two attempts for this basis already ended"}]}));
                continue;
            };
            let slug = repository(view, &json!(task))?;
            let candidate = json!({"task":task,"goal":entry["mission"],"repository":slug,
                "expected":thread["basis"]["task"]["expected"],"route":thread["generation"],
                "seat":self.settings.version,"last":last,
                "commit":crate::workspace::worker::seat_policy::report_commit(entry),
                "grounds":selection::offer_grounds(view, &task)});
            let Some((choice, repositories)) = nomination else {
                offers.push(candidate);
                continue;
            };
            if *choice != candidate {
                break;
            }
            let skipped = self.settings.skipped_for(self.host);
            let time = now();
            let checked = survey.checked_at;
            let current =
                rules::offer_current(time.saturating_sub(checked), checked.saturating_sub(time));
            let fit = survey
                .agents
                .iter()
                .any(|(agent, reading)| reading.fit(agent, skipped.contains(agent), current, time));
            if generated::seat_act(self.settings.enabled, landing, free > 0, true)
                != generated::SeatAct::Start
                || !rules::peer_start(
                    current,
                    fit,
                    repositories.contains(&slug),
                    occupying.is_none(),
                )
                || self.settings != seat_settings::settings(journal)?
                || lifecycle::main_session(journal)?.as_ref() != Some(&self.main)
            {
                return Ok(
                    json!({"act":"idle","reason":"ineligible","current":current,"fit":fit,"blocked":blocked}),
                );
            }
            let generation = entry["state"]["generation"]
                .as_u64()
                .ok_or("No task generation")?;
            let expected = candidate["expected"].to_string();
            let route = candidate["route"]
                .as_i64()
                .ok_or("Conversation has no generation")?;
            let Some(name) = resume::reserve(
                self.root,
                &task,
                basis,
                TRIGGER,
                generation,
                &view["sessions"],
            )?
            else {
                break;
            };
            db.execute(
                "INSERT INTO peer_starts(name,task,host,expected,generation,reserved_at,agent,state) VALUES(?1,?2,?3,?4,?5,unixepoch('now'),NULL,'reserved')",
                params![name, task, self.host, expected, route],
            )?;
            let row = named_row(&db, &name)?.ok_or("The reservation was not recorded")?;
            return self.reserved(view, &row, survey);
        }
        if nomination.is_some() {
            return Ok(json!({"act":"idle","reason":"stale"}));
        }
        let holdings = self.holdings(view, &db, &held, &peers)?;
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
            return Ok(json!({"act":"idle","reason":why,"held":holdings,"blocked":blocked}));
        }
        Ok(json!({"act":"offers","offers":offers,"held":holdings,"blocked":blocked}))
    }
}
