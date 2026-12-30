use super::{Result, client, generated, notices, overlord, view::named};
use crate::{
    board::episode::{Episode, idle_key},
    types::{Idle, WorkerIdle, WorkerLimit},
};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::path::Path;

pub(super) fn limit_notices(db: &Connection, task: &str) -> Result<Value> {
    let mut ids = db.prepare(
        "SELECT id FROM workspace_comments WHERE thread=?1 AND id GLOB 'worker-limit-*' ORDER BY sequence",
    )?;
    let rows = ids
        .query_map([task], |row| Ok(json!({"id": row.get::<_, String>(0)?})))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(Value::Array(rows))
}

pub(super) fn rested(p: &overlord::Pane) -> bool {
    p.state == "idle" && p.pending_questions == 0 && p.task["finished_at"].is_u64()
}

fn observable_completion(p: &overlord::Pane) -> bool {
    rested(p)
        || (p.agent == "pi"
            && p.state == "error"
            && !p.state_approx
            && p.pending_questions == 0
            && p.task["finished_at"].is_u64())
}

pub(super) struct Check<'a> {
    pub(super) record: &'a Value,
    pub(super) agent: Option<&'a overlord::Pane>,
    pub(super) facts: &'a generated::Facts,
    pub(super) assigned: bool,
    pub(super) registered: Option<&'a str>,
    pub(super) sortie: Option<&'a Value>,
    pub(super) comments: &'a Value,
    pub(super) last: Option<Episode>,
    pub(super) name: &'a str,
    pub(super) token: &'a str,
    pub(super) files: &'a std::path::Path,
    pub(super) tree: &'a std::path::Path,
}

struct Sample {
    request: Value,
    confirm: Option<WorkerIdle>,
}

fn limit(pane: &overlord::Pane) -> Option<WorkerLimit> {
    let terminal = &pane.task["terminal"];
    Some(WorkerLimit {
        kind: terminal["kind"].as_str()?.to_owned(),
        after_seq: terminal["after_seq"].as_u64()?,
        failed_at: terminal["failed_at"].as_u64()?,
        finished_at: pane.task["finished_at"].as_u64()?,
        retry_after_ms: terminal["retry_after_ms"].as_u64(),
        provider_session: pane.session_id.clone()?,
    })
}

pub(super) fn free_limit(pane: Option<&overlord::Pane>) -> bool {
    pane.and_then(limit)
        .is_some_and(|limit| limit.kind == "free_limit")
}

impl Check<'_> {
    fn sample(&self, pane: &overlord::Pane, sortie: &Value, first: bool) -> Option<Sample> {
        let (standing, same) = self.standing(pane);
        if !generated::observable(standing, self.assigned, same) {
            return None;
        }
        let provider = pane.session_id.as_deref()?;
        let limit = self.current_limit(pane, sortie);
        let basis = &sortie["basis"];
        let taken = sortie["recorded_at"].as_str()?;
        let sortie = sortie["id"].as_str()?;
        let mut command = json!({
            "operation":"wait","task":self.record["task"],
            "expected":basis,"sortie":sortie,
            "uncertain":true,"reason":"","resume_when":""
        });
        let sample = |key: String, command: Value, confirm| {
            Some(Sample {
                request: json!({"key":key,"command":command}),
                confirm,
            })
        };
        if let Some(ref notice) = limit {
            let id = notices::notice_key(notice, sortie);
            if named(self.comments, "id", &json!(id)).is_none() {
                command["worker_limit"] = json!(notice);
                return sample(id, command, None);
            }
        }
        // Peers connected to an older controller keep the existing limit protocol.
        let last = self.last.as_ref()?;
        // A repeated limit covers this completion even when it has no new notice.
        let now = super::this_machine::now_ms();
        let working = pane.state == "working";
        let finished_at = match &pane.task["finished_at"] {
            Value::Null if working => last.finished,
            at => at.as_u64()?,
        };
        let slot = self.slot(pane, sortie, now);
        let desired = generated::observation(
            standing,
            working,
            limit.is_some(),
            generated::idle_time(notices::millis(taken)?, finished_at, now, Idle::Alert),
            slot.as_ref().is_some_and(|s| s.quiet(now)),
            slot.as_ref().is_some_and(|s| s.moved_recently(now)),
            last.finished == finished_at && last.stage == Some(Idle::Alert),
        );
        let idle = WorkerIdle {
            provider_session: provider.to_owned(),
            finished_at,
            stage: generated::first_stage(last.finished, finished_at, desired, first && working),
        };
        if !notices::admits(last, &idle, taken, now) {
            return None;
        }
        command["worker_idle"] = json!(idle);
        let confirm = first && (working || desired == Idle::Alert);
        sample(
            idle_key(sortie, idle.finished_at, idle.stage),
            command,
            confirm.then_some(idle),
        )
    }

    fn slot(
        &self,
        pane: &overlord::Pane,
        sortie: &str,
        now: u64,
    ) -> Option<super::progress::State> {
        let claim = super::members::pane_claim(
            self.token,
            self.tree,
            self.files,
            self.record,
            Some(pane),
            Some(sortie.to_owned()),
        );
        super::progress::observe(&claim, None, now).ok()
    }

    fn standing(&self, pane: &overlord::Pane) -> (generated::Standing, bool) {
        let standing = generated::stand(&generated::Facts {
            rested: observable_completion(pane),
            ..*self.facts
        });
        let same = self.record["agent"] == pane.agent
            && pane.session_id.is_some()
            && self.registered == pane.session_id.as_deref();
        (standing, same)
    }

    fn current_limit(&self, pane: &overlord::Pane, sortie: &Value) -> Option<WorkerLimit> {
        let (standing, same) = self.standing(pane);
        let limit = limit(pane).filter(|_| pane.agent == "opencode")?;
        let holds = if sortie["id"].is_null() {
            standing == generated::Standing::Finished && self.assigned && same
        } else {
            let taken = sortie["recorded_at"].as_str()?;
            notices::qualifies(&limit, taken, standing, self.assigned, same)
        };
        holds.then_some(limit)
    }

    pub fn sync(mut self, base: &str, endpoint: &str, key: &Path) -> Result<Option<String>> {
        let context = super::limit_recovery::Context {
            name: self.name,
            token: self.token,
            files: self.files,
            endpoint,
            base,
            key,
        };
        let (Some(p), Some(sortie)) = (self.agent, self.sortie) else {
            super::limit_recovery::cleanup(&context);
            return Ok(None);
        };
        let limit = self.current_limit(p, sortie);
        let note = super::limit_recovery::observe(&context, self.record, sortie, p, limit);
        if sortie["id"].is_null() {
            return Ok(note);
        }
        let Some(sample) = self.sample(p, sortie, true) else {
            return Ok(note);
        };
        let send = |request: &Value| {
            client::json_call_timed(endpoint, key, "commands", Some(request), 8).map(|_| ())
        };
        let Some(candidate) = sample.confirm else {
            send(&sample.request)?;
            return Ok(note);
        };
        if candidate.stage == Idle::Observed {
            send(&sample.request)?;
            self.last = Some(Episode {
                finished: candidate.finished_at,
                stage: Some(Idle::Observed),
            });
        }
        let panes = overlord::sessions(base)?;
        let confirmed = panes.iter().find(|q| {
            !q.state_approx
                && q.agent == p.agent
                && q.pane == p.pane
                && q.pid == p.pid
                && q.started == p.started
                && q.cwd == p.cwd
                && q.session_id == p.session_id
        });
        if let Some(current) = confirmed.and_then(|q| self.sample(q, sortie, false)) {
            send(&current.request)?;
        }
        Ok(note)
    }
}

#[cfg(test)]
mod pi_error_observation_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_a_certain_finished_pi_error_is_an_observable_completion() {
        let mut value = json!({"pane":"%1", "agent":"pi", "state":"error", "state_approx":false,
            "pending_questions":0, "session_id":"session", "latest_request":null,
            "task":{"finished_at":42}});
        let observe = |v| observable_completion(&serde_json::from_value(v).unwrap());
        assert!(observe(value.clone()));
        for (field, changed) in [
            ("agent", json!("codex")),
            ("state", json!("working")),
            ("state_approx", json!(true)),
            ("pending_questions", json!(1)),
            ("task", json!({})),
        ] {
            let original = value[field].clone();
            value[field] = changed;
            assert!(!observe(value.clone()), "{field}");
            value[field] = original;
        }
    }
}

#[test]
fn a_worker_nobody_watches_clears_the_limit_it_showed() {
    crate::test_child::in_a_child(|root| {
        crate::test_child::repository(root);
        let claim = crate::slots::claim(&root.join("repo"), "w1", "HEAD").unwrap();
        let tree = Path::new(claim["tree"].as_str().unwrap());
        let files = super::slot_files::control(tree).unwrap();
        std::fs::create_dir_all(&files).unwrap();
        let saved = files.join("free-limit.json");
        let shown = json!({"episode":"","state":"","reason":"","condition":true});
        std::fs::write(&saved, shown.to_string()).unwrap();
        let key = root.join("w1.key");
        std::fs::write(&key, "w1:secret").unwrap();
        let rows = json!({"conditions":[]}).to_string();
        let (base, _) = crate::test_http::serve(vec![(200, rows)]);
        let check = Check {
            record: &Value::Null,
            agent: None,
            facts: &generated::Facts {
                gone: true,
                matching: false,
                marked: false,
                registered: false,
                certain: false,
                exited: false,
                taken: false,
                reported: false,
                rested: false,
                dirty: false,
                assigned: false,
                alive: false,
            },
            assigned: false,
            registered: None,
            sortie: None,
            comments: &Value::Null,
            last: None,
            name: "w1",
            token: claim["token"].as_str().unwrap(),
            files: &files,
            tree,
        };
        assert_eq!(
            check
                .sync("", &format!("{base}/agent-company"), &key)
                .unwrap(),
            None
        );
        let left: Value = serde_json::from_slice(&std::fs::read(&saved).unwrap()).unwrap();
        assert_eq!(left["condition"], false);
    });
}
