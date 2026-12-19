//! A waiting or repair restart overtaken by main's reject or revision between launch and assignment.
use super::{Result, credentials, generated, named, overlord, resume};
use crate::{slots, storage};
use serde_json::{Value, json};
use std::{fs, path::Path};

pub(super) struct Restart<'a> {
    pub store: &'a Path,
    pub name: &'a str,
    pub record: &'a Value,
    pub starter: Option<&'a str>,
}

impl Restart<'_> {
    /// A replayed receipt may predate a later handoff or revision.
    pub fn assigned(&self, view: &Value) -> Result<bool> {
        let db = storage::read_database(&self.store.join("journal.sqlite3"))?;
        let thread = named(&view["threads"], "id", &self.record["task"])
            .ok_or("Missing restart conversation")?;
        let (input, output): (String, String) = db.query_row(
            "SELECT request,receipt FROM workspace_requests WHERE key=?1",
            [format!("{}-assign", self.name)],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let request: Value = serde_json::from_str(&input)?;
        let receipt: Value = serde_json::from_str(&output)?;
        let cmd = &request["command"];
        let current = &thread["basis"]["task"]["expected"];
        let routed = thread["session"] == self.name
            && receipt["result"]["session"] == self.name
            && receipt["result"]["generation"] == thread["generation"];
        let attempt = cmd["thread"] == self.record["task"]
            && cmd["resume_report"] == self.record["resume_report"]
            && cmd["resume_trigger"] == self.record["resume_trigger"];
        let revision = |basis: &Value| basis["revision"].as_u64().ok_or("Missing restart revision");
        Ok(generated::restart_key(
            attempt,
            routed,
            revision(&cmd["expected"])?,
            revision(current)?,
            cmd["expected"]["generation"] == current["generation"],
        ))
    }

    pub fn displaced(
        &self,
        tree: &Path,
        view: &Value,
        facts: &generated::Facts,
        panes: &[overlord::Pane],
    ) -> Result<bool> {
        let Self {
            store,
            name,
            record,
            starter,
        } = *self;
        let (Some(task), Some(report), Some(trigger), Some(starter)) = (
            record["task"].as_str(),
            record["resume_report"].as_str(),
            record["resume_trigger"].as_str(),
            starter,
        ) else {
            return Ok(false);
        };
        let tasks = &view["journal"]["tasks"];
        let Some(entry) = named(tasks, "id", &record["task"]) else {
            return Ok(false);
        };
        let phase = serde_json::from_value(entry["state"]["phase"].clone())?;
        if record["seat_start"] != false || !generated::idle(phase) || facts.registered {
            return Ok(false);
        }
        let Some(session) = named(&view["sessions"], "id", &json!(name)) else {
            return Ok(false);
        };
        let grant_id = format!("{name}-grant");
        let Some(grant) = named(&view["grants"], "id", &json!(grant_id)) else {
            return Ok(false);
        };
        let Some(number) = name.strip_prefix(&resume::prefix(task)) else {
            return Ok(false);
        };
        let attempts = storage::read_database(&store.join("worker-resume.sqlite"))?;
        let reserved = attempts.prepare(
            "SELECT 1 FROM attempts WHERE task=?1 AND report=?2 AND trigger=?3 AND last=?4 AND count>0",
        )?.exists([task, report, trigger, number])?;
        let db = storage::read_database(&store.join("journal.sqlite3"))?;
        let tx = db.unchecked_transaction()?;
        super::super::delivery::main_history::ensure(&tx)?;
        let sent = |suffix: &str| -> Result<Option<(Value, i64)>> {
            use rusqlite::OptionalExtension;
            let row: Option<(String, i64)> = tx
                .query_row(
                    "SELECT receipt,sequence FROM workspace_requests WHERE key=?1",
                    [format!("{name}-{suffix}")],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?;
            Ok(row
                .map(|(raw, sequence)| {
                    Ok::<_, serde_json::Error>((serde_json::from_str(&raw)?, sequence))
                })
                .transpose()?)
        };
        let receipt = |suffix: &str| -> Result<Option<Value>> { Ok(sent(suffix)?.map(|(r, _)| r)) };
        // The launch is main's own when the acting session is main now or held main as it was sent.
        let by_main = |acting: &Value, sequence: i64| -> Result<bool> {
            Ok(*acting == starter
                || tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM main_binds b WHERE b.session=?1 AND b.sequence<?2 AND ?2<b.until)",
                    rusqlite::params![acting.as_str(), sequence],
                    |r| r.get(0),
                )?)
        };
        let begun = match sent("register")? {
            Some((r, sequence)) => r["result"] == *session && by_main(&r["acting"], sequence)?,
            None => false,
        };
        let granted = match sent("grant")? {
            Some((_, sequence)) => by_main(&grant["acting"], sequence)?,
            None => false,
        };
        let revoked = match sent("revoke")? {
            Some((r, sequence)) => {
                by_main(&r["acting"], sequence)?
                    && r["result"]["grant"] == grant_id
                    && r["result"]["revoked_at"] == grant["revoked_at"]
            }
            None => false,
        };
        let exact = reserved
            && resume::valid_trigger(&tx, task, report, trigger)?
            && receipt("assign")?.is_none()
            && begun
            && session["engine"] == record["agent"]
            && grant["issuer"] == "administration"
            && granted
            && grant["session"] == name
            && grant["scope"] == json!({"kind":"target","key":format!("task:{task}")})
            && grant["capabilities"] == json!(["work"])
            && (grant["revoked_at"].is_null() || (facts.gone && revoked));
        let repair = trigger == resume::repair_key(task, report);
        // Acceptance retains the original report. Cancellation and revision clear ownership.
        let retained = entry["latest_report"] == report && entry["state"]["phase"] == "accepted";
        let cleared = entry["current_sortie"].is_null() && entry["latest_report"].is_null();
        let displaced = (retained || cleared)
            && entry["reports"]
                .as_array()
                .and_then(|rs| rs.last())
                .is_some_and(|r| {
                    let (basis, state) = (&r["basis"], &entry["state"]);
                    r["id"] == report
                        && basis["revision"]
                            .as_u64()
                            .zip(state["revision"].as_u64())
                            .is_some_and(|(before, current)| {
                                let generation = |v: &Value| v["generation"].as_u64();
                                let same = generation(basis).is_some()
                                    && generation(basis) == generation(state);
                                generated::report_overtaken(
                                    phase,
                                    repair,
                                    r["outcome"].as_str().unwrap_or_default(),
                                    r["commit"].is_string(),
                                    before,
                                    current,
                                    same,
                                )
                            })
                });
        let unowned = named(&view["threads"], "id", &record["task"])
            .is_some_and(|t| t["target"] == json!({"kind":"task","id":task}))
            && view["threads"]
                .as_array()
                .is_some_and(|ts| ts.iter().all(|t| t["session"] != name))
            && tasks.as_array().is_some_and(|ts| {
                ts.iter().all(|t| {
                    t["sorties"]
                        .as_array()
                        .is_some_and(|ss| ss.iter().all(|s| s["owner"] != name))
                })
            })
            && view["grants"].as_array().is_some_and(|gs| {
                gs.iter()
                    .all(|g| g["session"] != name || g["id"] == grant_id)
            });
        let path = credentials::path(store, Some(name))?;
        let keyless = matches!(fs::symlink_metadata(path), Err(e) if e.kind() == std::io::ErrorKind::NotFound);
        let cwd = record["cwd"].as_str().ok_or("Missing worker directory")?;
        if !super::window::launch_dir(tree, cwd) {
            return Ok(false);
        }
        let same_pane = panes
            .iter()
            .filter(|p| p.pane == record["pane"] || super::window::launch_dir(tree, &p.cwd))
            .all(|p| {
                !facts.gone
                    && p.pane == record["pane"]
                    && !p.state_approx
                    && (if facts.exited {
                        p.agent == "shell"
                    } else {
                        p.agent == record["agent"]
                            && json!(p.session_id) == session["provider_session"]
                    })
            });
        // A tree Git cannot read proves nothing and keeps the slot.
        let referenced = tree.is_dir() && slots::unreferenced(tree).is_ok_and(|loose| !loose);
        let proven =
            generated::restart_evidence(exact, displaced, keyless, unowned, same_pane, referenced);
        Ok(generated::displaced(facts, proven))
    }
}
