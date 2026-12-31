//! Discovery is advisory. Only a fresh nomination can consume an attempt.
use super::controller::Controller;
use crate::journal::generated::Phase;
use crate::worker::machines::survey::Survey;
use crate::worker::rotation_generated as rules;
use crate::worker::this_machine::now_ms;
use crate::worker::view;
use crate::worker::{Result, machines::retire};
use crate::worker::{seat, seat_settings, view::named};
use crate::{
    client, lifecycle,
    worker::{
        generated, holdings,
        ledger::{self, Reservation},
        prompt::prompt_tail,
        repository,
    },
};
use rusqlite::{Connection, params};
use serde_json::{Value, json};

const TRIGGER: &str = "peer";

pub(super) fn journal_version(db: &Connection) -> rusqlite::Result<i64> {
    db.query_row("PRAGMA data_version", [], |row| row.get(0))
}

fn expected(thread: &Value, entry: &Value) -> Value {
    let mut expected = thread["basis"]["task"]["expected"].clone();
    if let Some(report) = seat::waiting(entry) {
        expected["resume_report"] = json!(report);
    } else {
        let basis = seat::attempt_basis(entry);
        if !basis.is_empty() {
            expected["attempt_basis"] = json!(basis);
        }
    }
    expected
}

fn binds_report(row: &Reservation) -> bool {
    row.expected["resume_report"].is_string() || row.expected["attempt_basis"].is_string()
}

fn matching_task<'a>(row: &Reservation, view: &'a Value) -> Option<&'a Value> {
    let id = json!(row.task);
    let entry = named(&view["journal"]["tasks"], "id", &id)?;
    if row.expected["attempt_basis"].is_string() && entry["state"]["phase"] != "ready" {
        return None;
    }
    let thread = named(&view["threads"], "id", &id)?;
    (thread["generation"] == row.generation && expected(thread, entry) == row.expected)
        .then_some(entry)
}

fn held_elsewhere(root: &std::path::Path, row: &Reservation, entry: &Value) -> Result<bool> {
    let mut held = holdings::held_all(root)?;
    held.retain(|hold| hold.owner != row.name);
    let sortie = entry["current_sortie"].as_str();
    Ok(holdings::already_held(&held, &row.task, sortie))
}

fn include_sortie(reply: &mut Value, entry: &Value) {
    if entry["current_sortie"].is_string() {
        reply["current_sortie"] = entry["current_sortie"].clone();
    }
}

/// A peer the controller's current Overlord roster lists as another machine.
fn on_roster(view: &Value, host: &str) -> Result<()> {
    let machines = &view["seat"]["machines"];
    if host.trim().is_empty()
        || machines[0]["fresh"] != true
        || !named(machines, "host", &json!(host)).is_some_and(|m| m["local"] == false)
    {
        return Err("Peer absent from the current controller roster".into());
    }
    Ok(())
}

impl Controller<'_> {
    pub(super) fn registration_current(
        &self,
        journal: &Connection,
        row: &Reservation,
        thread: &Value,
    ) -> Result<bool> {
        let assigned = thread["session"] == row.name;
        if !assigned && thread["generation"] != row.generation {
            return Ok(false);
        }
        if !binds_report(row) {
            return Ok(thread["basis"]["task"]["expected"] == row.expected
                && thread["session"].as_str().is_none_or(|holder| {
                    holder == self.main
                        || assigned
                        || named(&self.view["sessions"], "id", &json!(holder)).is_none()
                }));
        }
        let view = client::json_call(self.endpoint, &self.key, seat::STATE, None)?;
        let (tasks, _) = seat::available(&view, &self.main, || (self.landing)(journal))?;
        let Some(entry) = matching_task(row, &view) else {
            return Ok(false);
        };
        Ok(tasks.contains(&row.task)
            && expected(thread, entry) == row.expected
            && !held_elsewhere(self.root, row, entry)?)
    }

    fn survey_fit(&self, survey: &Survey) -> (bool, bool) {
        let skipped = self.settings.skipped_for(self.host);
        let time = now_ms();
        let checked = survey.checked_at;
        let current =
            rules::offer_current(time.saturating_sub(checked), checked.saturating_sub(time));
        let fit = survey.agents.iter().any(|(agent, reading)| {
            let models = self.settings.models_for(agent);
            reading.fit(agent, models, skipped.contains(agent), current, time)
        });
        (current, fit)
    }

    fn replay(
        &mut self,
        journal: &Connection,
        row: &Reservation,
        survey: &Survey,
        free: usize,
        seat_view: seat::SeatView,
    ) -> Result<Value> {
        if !binds_report(row) {
            return self.reserved(row, survey);
        }
        self.view = seat_view(journal, self.root, &self.main)?;
        on_roster(&self.view, self.host)?;
        if named(&self.view["sessions"], "id", &json!(row.name)).is_some() {
            return Ok(json!({"act":"busy","name":row.name,"task":row.task}));
        }
        let Some(entry) = matching_task(row, &self.view) else {
            return Ok(
                json!({"act":"idle","reason":"stale","name":row.name,"task":row.task,
                "says":format!("Look: the task, report or route changed for {} on {}. Confirm its pane is gone before sending finish for this reservation.",row.name,row.host)}),
            );
        };
        self.settings = seat_settings::settings(journal)?;
        let (tasks, landing) = seat::available(&self.view, &self.main, || (self.landing)(journal))?;
        let ready = tasks.contains(&row.task) && !held_elsewhere(self.root, row, entry)?;
        if generated::seat_act(self.settings.enabled, landing, free > 0, ready)
            != generated::SeatAct::Start
        {
            let why = rules::peer_idle(self.settings.enabled, landing, free > 0, true, false);
            return Ok(json!({"act":"idle","reason":why,"name":row.name,"task":row.task}));
        }
        let (current, fit) = self.survey_fit(survey);
        if !current || !fit || lifecycle::main_session(journal)?.as_ref() != Some(&self.main) {
            return Ok(
                json!({"act":"idle","reason":"ineligible","name":row.name,"task":row.task,
                "current":current,"fit":fit}),
            );
        }
        self.reserved(row, survey)
    }

    fn recall(&self, db: &Connection, row: &Reservation) -> Result<()> {
        let Some(task) = retire::task_document(db, &row.task)? else {
            return Ok(());
        };
        if task.state.phase != Phase::Cancelled || !retire::eligible(db, row, &task)? {
            return Ok(());
        }
        let name = &row.name;
        let generation = retire::assigned(db, row)?;
        if retire::revoked(db, name, &row.task)? == Some(false) {
            self.administer(format!("{name}-cancel-revoke"),
                json!({"operation":"revoke","grant":format!("{name}-grant"),"cancelled_peer":name,"reason":"The peer task was cancelled"}))?;
        }
        if let Some(generation) = generation {
            self.command(format!("{name}-cancel-return-{generation}"),
                json!({"operation":"return_thread","thread":row.task,"session":name,"generation":generation,"peer_recall":true}))?;
        }
        Ok(())
    }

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
        let mut reply = json!({"act":"reserved","name":row.name,"task":row.task,"repository":slug,
            "skip":skip,"models":self.settings.models,"tail":prompt_tail(&self.view, &row.task, &slug)});
        if let Some(entry) = named(&self.view["journal"]["tasks"], "id", &json!(row.task)) {
            include_sortie(&mut reply, entry);
        }
        Ok(reply)
    }

    fn holdings(&self, held: &[holdings::Hold], peers: &[Reservation]) -> Result<Vec<Value>> {
        let confirmed = ledger::confirmed(self.root).ok_or("The start ledger is unread")?;
        let mut rows = Vec::new();
        for hold in held.iter().filter(|h| h.live) {
            let (name, task) = (&hold.owner, &hold.task);
            let row = peers.iter().find(|r| r.name == *name);
            let entry = task
                .as_ref()
                .and_then(|id| named(&self.view["journal"]["tasks"], "id", &json!(id)));
            if let Some(turn) = &hold.turn
                && !entry
                    .and_then(|t| t["current_sortie"].as_str())
                    .is_some_and(|s| turn.names(s))
            {
                continue;
            }
            let confirmed = match row {
                Some(peer) => peer.state == "registered",
                None => task
                    .as_ref()
                    .is_some_and(|task| confirmed.contains(&(name.clone(), task.clone()))),
            };
            let phase = rules::peer_phase(
                entry.is_some_and(|t| named(&t["reports"], "actor", &json!(name)).is_some()),
                entry.is_some_and(|t| view::active(t, name).is_some()),
                row.is_some_and(|r| r.state == "reserved"),
                confirmed,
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
        mut self,
        journal: &Connection,
        survey: &Survey,
        nomination: Option<(&Value, &[String], i64)>,
        free: usize,
        seat_view: seat::SeatView,
    ) -> Result<Value> {
        if survey.host != self.host {
            return Err("Peer survey names another host".into());
        }
        if survey.overloaded(now_ms()) {
            return Ok(json!({"act":"idle","reason":"overloaded"}));
        }
        on_roster(&self.view, self.host)?;
        let db = ledger::write(self.root)?;
        let peers = ledger::open(self.root)?;
        let mine: Vec<_> = peers.iter().filter(|r| r.host == self.host).collect();
        let reserved = mine.iter().find(|r| r.state == "reserved");
        for row in &mine {
            if row.state == "registered" {
                self.recall(journal, row)?;
            }
        }
        let mut writer = crate::storage::database(&self.root.join("journal.sqlite3"))?;
        let guard = writer.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        if let Some((_, _, version)) = nomination
            && journal_version(journal)? != version
        {
            self.view = seat_view(&guard, self.root, &self.main)?;
            on_roster(&self.view, self.host)?;
        }
        let journal = &*guard;
        let mut occupying = None;
        for row in &mine {
            if row.state == "registered" && retire::occupies(journal, row)? {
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
                return self.replay(
                    journal,
                    reserved.ok_or("No reserved row")?,
                    survey,
                    free,
                    seat_view,
                );
            }
            rules::PeerReserve::Busy => {
                let row = occupying.ok_or("No occupying row")?;
                return Ok(json!({"act":"busy","name":row.name,"task":row.task}));
            }
            rules::PeerReserve::Fresh => {}
        }
        // The journal transaction fences a new reservation against an intent update.
        // Existing reservations were handled above and can still be recovered/finished.
        self.settings = seat_settings::settings(journal)?;
        let paused = self
            .settings
            .route_intents
            .as_ref()
            .and_then(|routes| routes.get(self.host))
            .and_then(Option::as_ref)
            .map(|intent| intent.paused);
        if !crate::threads::generated::route_allows(paused) {
            return Ok(
                json!({"act":"idle", "reason":if paused == Some(true) { "route_paused" } else { "route_unknown" }}),
            );
        }
        let (candidates, landing) =
            seat::available(&self.view, &self.main, || (self.landing)(journal))?;
        let held = holdings::held_all(self.root)?;
        let mut offers = Vec::new();
        let mut exhausted = false;
        for task in candidates {
            if nomination.is_some_and(|(c, _, _)| c["task"] != task) {
                continue;
            }
            let entry =
                named(&self.view["journal"]["tasks"], "id", &json!(task)).ok_or("No task")?;
            if holdings::already_held(&held, &task, entry["current_sortie"].as_str()) {
                continue;
            }
            let thread =
                named(&self.view["threads"], "id", &json!(task)).ok_or("No task conversation")?;
            let basis = seat::attempt_basis(entry);
            let Some((last, _)) = ledger::next_attempt(&db, &task, basis, TRIGGER)? else {
                exhausted = true;
                continue;
            };
            let slug = repository(&self.view, &json!(task))?;
            let mut candidate = json!({"task":task,"goal":entry["mission"],"repository":slug,
                "expected":expected(thread, entry),"route":thread["generation"],
                "seat":self.settings.version,"last":last});
            include_sortie(&mut candidate, entry);
            let Some((choice, repositories, _)) = nomination else {
                offers.push(candidate);
                continue;
            };
            if *choice != candidate {
                break;
            }
            let (current, fit) = self.survey_fit(survey);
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
                return Ok(json!({"act":"idle","reason":"ineligible","current":current,"fit":fit}));
            }
            let generation = entry["state"]["generation"]
                .as_u64()
                .ok_or("No task generation")?;
            let expected = candidate["expected"].to_string();
            let route = candidate["route"]
                .as_i64()
                .ok_or("Conversation has no generation")?;
            let Some(name) = ledger::reserve(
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
            let row = ledger::named_row(&db, &name)?.ok_or("The reservation was not recorded")?;
            return self.reserved(&row, survey);
        }
        if nomination.is_some() {
            return Ok(json!({"act":"idle","reason":"stale"}));
        }
        let holdings = self.holdings(&held, &peers)?;
        if generated::seat_act(self.settings.enabled, landing, free > 0, !offers.is_empty())
            != generated::SeatAct::Start
        {
            let why = rules::peer_idle(
                self.settings.enabled,
                landing,
                free > 0,
                !holdings.is_empty(),
                exhausted,
            );
            return Ok(json!({"act":"idle","reason":why,"held":holdings}));
        }
        Ok(json!({"act":"offers","offers":offers,"held":holdings}))
    }
}

#[test]
fn only_another_machine_on_a_fresh_roster_is_a_peer() {
    let on = |fresh: bool, host: &str| {
        let machines = json!([
            {"host":"home","local":true,"fresh":fresh},
            {"host":"laptop","local":false,"fresh":true}
        ]);
        on_roster(&json!({"seat":{"machines":machines}}), host).is_ok()
    };
    assert!(on(true, "laptop"));
    assert!(!on(false, "laptop"));
    for host in ["home", "removed", " "] {
        assert!(!on(true, host), "{host}");
    }
}
