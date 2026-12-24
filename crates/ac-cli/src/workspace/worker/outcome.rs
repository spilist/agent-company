use super::generated::Idle;
use super::{Result, client, generated, overlord, reclaim::named};
use crate::workspace::{
    task_time::timestamp,
    types::{WorkerIdle, WorkerLimit},
};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{Value, json};
use std::path::Path;

pub(super) fn active<'a>(task: &'a Value, name: &str) -> Option<&'a Value> {
    let current = named(&task["sorties"], "id", &task["current_sortie"])?;
    (task["state"]["phase"] == "running" && current["owner"] == name).then_some(current)
}

impl WorkerLimit {
    pub(crate) fn notice_key(&self, sortie: &str) -> String {
        let episode = generated::limit_episode(sortie, &self.kind, self.after_seq);
        format!(
            "worker-limit-{}",
            crate::storage::digest(episode.as_bytes())
        )
    }

    pub(crate) fn qualifies(
        &self,
        taken: &str,
        standing: generated::Standing,
        assigned: bool,
        same: bool,
    ) -> bool {
        let Some(start) = millis(taken) else {
            return false;
        };
        generated::limit_alert(
            standing,
            assigned,
            same,
            &self.kind,
            start,
            self.failed_at,
            self.finished_at,
        )
    }
}

pub(in crate::workspace) fn millis(text: &str) -> Option<u64> {
    (timestamp(text)?.unix_timestamp_nanos() / 1_000_000)
        .try_into()
        .ok()
}

#[derive(Default, serde::Deserialize, serde::Serialize)]
pub(in crate::workspace) struct Episode {
    finished: u64,
    stage: Option<Idle>,
}

fn prefix(sortie: &str) -> String {
    format!("worker-idle-{}-", crate::storage::digest(sortie.as_bytes()))
}

impl Episode {
    // The latest native completion wins, even if an older read arrived later.
    // On a tie the controller only admits forward transitions. A quota closes it.
    fn latest(
        db: &Connection,
        task: &str,
        sortie: &str,
    ) -> Result<Option<(String, u64, Option<String>)>> {
        Ok(db.query_row(
            "SELECT key, COALESCE(json_extract(request,'$.command.worker_idle.finished_at'),
                             json_extract(request,'$.command.worker_limit.finished_at')) AS finished,
                    json_extract(request,'$.command.worker_idle.stage')
             FROM workspace_requests
             WHERE key IN (
               SELECT key FROM workspace_requests WHERE key GLOB ?1
               UNION ALL
               SELECT id FROM workspace_comments WHERE thread=?2 AND id GLOB 'worker-limit-*'
                 AND json_extract(source,'$.kind')='wait_notice'
             ) AND json_extract(request,'$.command.sortie')=?3
               AND json_extract(request,'$.command.task')=?2 AND typeof(finished)='integer' AND finished>0
               AND EXISTS (SELECT 1 FROM workspace_threads t JOIN workspace_grants g ON g.session=t.session
                 WHERE t.id=?2 AND t.session=json_extract(request,'$.actor')
                   AND g.revoked_at IS NULL AND g.id=t.session||'-grant')
             ORDER BY finished DESC, sequence DESC LIMIT 1",
            [&format!("{}*", prefix(sortie)), task, sortie],
            |r| Ok((r.get(0)?, r.get::<_, i64>(1)?.unsigned_abs(), r.get(2)?))
        ).optional()?)
    }

    pub(in crate::workspace) fn last(db: &Connection, task: &str, sortie: &str) -> Result<Self> {
        let Some((_, finished, mark)) = Self::latest(db, task, sortie)? else {
            return Ok(Self::default());
        };
        let stage = match mark {
            Some(s) => serde_json::from_value(Value::String(s))?,
            None => Idle::Closed,
        };
        Ok(Self {
            finished,
            stage: Some(stage),
        })
    }

    pub(in crate::workspace) fn current(
        db: &Connection,
        task: &str,
        sortie: &str,
    ) -> Result<Option<String>> {
        let last = Self::last(db, task, sortie)?;
        Ok((last.stage == Some(Idle::Alert)).then(|| idle_key(sortie, last.finished, Idle::Alert)))
    }

    pub(in crate::workspace) fn notice(
        db: &Connection,
        task: &str,
        sortie: &str,
    ) -> Result<Option<(String, u64)>> {
        let Some((key, finished, stage)) = Self::latest(db, task, sortie)? else {
            return Ok(None);
        };
        let open = stage.is_none() || Self::current(db, task, sortie)?.is_some();
        Ok(open.then_some((key, finished)))
    }
}

fn idle_key(sortie: &str, finished: u64, stage: Idle) -> String {
    // 12 + 64 + 1 + at most 16 hex digits + 2 fits the 96-byte request key.
    let tag = match stage {
        Idle::Observed => "o",
        Idle::Alert => "a",
        Idle::Closed => "c",
    };
    format!("{}{finished:x}-{tag}", prefix(sortie))
}

impl WorkerIdle {
    pub(in crate::workspace) fn key(&self, sortie: &str) -> String {
        idle_key(sortie, self.finished_at, self.stage)
    }

    pub(in crate::workspace) fn valid(&self, taken: &str, now: u64, last: &Episode) -> bool {
        generated::advance(
            last.finished,
            self.finished_at,
            last.stage.unwrap_or(Idle::Closed),
            self.stage,
        ) && millis(taken)
            .is_some_and(|t| generated::idle_time(t, self.finished_at, now, self.stage))
    }
}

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

pub(super) struct Check<'a> {
    pub(super) record: &'a Value,
    pub(super) agent: Option<&'a overlord::Pane>,
    pub(super) facts: &'a generated::Facts,
    pub(super) assigned: bool,
    pub(super) registered: Option<&'a str>,
    pub(super) sortie: &'a Value,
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

pub(super) fn limit(pane: &overlord::Pane) -> Option<WorkerLimit> {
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

impl Check<'_> {
    fn sample(&self, pane: &overlord::Pane, first: bool) -> Option<Sample> {
        let standing = generated::stand(&generated::Facts {
            rested: rested(pane),
            ..*self.facts
        });
        let provider = pane.session_id.as_deref()?;
        let same = self.record["agent"] == pane.agent && self.registered == Some(provider);
        if !generated::observable(standing, self.assigned, same) {
            return None;
        }
        let sortie = self.sortie["id"].as_str()?;
        let taken = self.sortie["recorded_at"].as_str()?;
        let mut command = json!({
            "operation":"wait","task":self.record["task"],
            "expected":self.sortie["basis"],"sortie":sortie,
            "uncertain":true,"reason":"","resume_when":""
        });
        let sample = |key: String, command: Value, confirm| {
            Some(Sample {
                request: json!({"key":key,"command":command}),
                confirm,
            })
        };
        let limit = limit(pane).filter(|l| {
            pane.agent == "opencode" && l.qualifies(taken, standing, self.assigned, same)
        });
        if let Some(ref notice) = limit {
            let id = notice.notice_key(sortie);
            if named(self.comments, "id", &json!(id)).is_none() {
                command["worker_limit"] = json!(notice);
                return sample(id, command, None);
            }
        }
        // Peers connected to an older controller keep the existing limit protocol.
        let last = self.last.as_ref()?;
        // A repeated limit covers this completion even when it has no new notice.
        let now = u64::try_from(time::OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000)
            .ok()?;
        let working = pane.state == "working";
        let finished_at = match &pane.task["finished_at"] {
            Value::Null if working => last.finished,
            at => at.as_u64()?,
        };
        let slot = self.slot(pane, now);
        let desired = generated::observation(
            standing,
            working,
            limit.is_some(),
            generated::idle_time(millis(taken)?, finished_at, now, Idle::Alert),
            slot.as_ref().is_some_and(|s| s.quiet(now)),
            slot.as_ref().is_some_and(|s| s.moved_recently(now)),
            last.finished == finished_at && last.stage == Some(Idle::Alert),
        );
        let idle = WorkerIdle {
            provider_session: provider.to_owned(),
            finished_at,
            stage: generated::first_stage(last.finished, finished_at, desired, first && working),
        };
        if !idle.valid(taken, now, last) {
            return None;
        }
        command["worker_idle"] = json!(idle);
        let confirm = first && (working || desired == Idle::Alert);
        sample(idle.key(sortie), command, confirm.then_some(idle))
    }

    fn slot(&self, pane: &overlord::Pane, now: u64) -> Option<super::progress::State> {
        let claim = super::progress::pane_claim(
            self.token,
            self.tree,
            self.files,
            self.record,
            Some(pane),
            self.sortie["id"].as_str().map(str::to_owned),
            now,
        );
        super::progress::observe(&claim, None, now).ok()
    }

    fn current_limit(&self, pane: &overlord::Pane) -> Option<WorkerLimit> {
        let standing = generated::stand(&generated::Facts {
            rested: rested(pane),
            ..*self.facts
        });
        let provider = pane.session_id.as_deref()?;
        let same = self.record["agent"] == pane.agent && self.registered == Some(provider);
        let limit = limit(pane)?;
        if self.sortie["id"].is_null() {
            return (pane.agent == "opencode"
                && standing == generated::Standing::Finished
                && self.assigned
                && same)
                .then_some(limit);
        }
        let taken = self.sortie["recorded_at"].as_str()?;
        (pane.agent == "opencode" && limit.qualifies(taken, standing, self.assigned, same))
            .then_some(limit)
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
        let Some(p) = self.agent else {
            super::limit_recovery::cleanup(&context);
            return Ok(None);
        };
        let limit = self.current_limit(p);
        let note = super::limit_recovery::observe(&context, self.record, self.sortie, p, limit);
        if self.sortie["id"].is_null() {
            return Ok(note);
        }
        let Some(sample) = self.sample(p, true) else {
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
        if let Some(current) = confirmed.and_then(|q| self.sample(q, false)) {
            send(&current.request)?;
        }
        Ok(note)
    }
}
