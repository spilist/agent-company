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

fn millis(text: &str) -> Option<u64> {
    (timestamp(text)?.unix_timestamp_nanos() / 1_000_000)
        .try_into()
        .ok()
}

#[derive(Default, serde::Deserialize, serde::Serialize)]
pub(in crate::workspace) struct Episode {
    finished: u64,
    open: bool,
}

impl Episode {
    // An equal or later quota observation wins even if a later poll drops
    // the terminal details. Recovery uses a receipt without a new message.
    pub(in crate::workspace) fn last(db: &Connection, task: &str, sortie: &str) -> Result<Self> {
        Ok(db
            .query_row(
                "SELECT COALESCE(json_extract(r.request,'$.command.worker_idle.finished_at'),
                                json_extract(r.request,'$.command.worker_limit.finished_at')) AS finished,
                   c.id GLOB 'worker-idle-*' AND EXISTS(
                     SELECT 1 FROM workspace_threads t JOIN workspace_grants g ON g.session=t.session
                     WHERE t.id=c.thread AND t.session=c.actor AND g.revoked_at IS NULL
                       AND g.id=c.actor||'-grant') AND NOT EXISTS(
                     SELECT 1 FROM workspace_requests b
                     WHERE b.key='worker-back-'||substr(c.id,1+length('worker-idle-'))
                     AND json_extract(b.request,'$.actor')=c.actor
                     AND json_extract(b.request,'$.command.worker_idle.resumed')=1) AS active
                 FROM workspace_comments c JOIN workspace_requests r ON r.key=c.id
                 WHERE c.thread=?1 AND (c.id GLOB 'worker-idle-*' OR c.id GLOB 'worker-limit-*')
                   AND json_extract(c.source,'$.kind')='wait_notice'
                   AND json_extract(r.request,'$.actor')=c.actor
                   AND json_extract(r.request,'$.command.sortie')=?2
                   AND typeof(finished)='integer' AND finished>0
                 ORDER BY finished DESC,active LIMIT 1",
                [task, sortie],
                |r| {
                    Ok(Self {
                        finished: r.get::<_, i64>(0)?.unsigned_abs(),
                        open: r.get(1)?,
                    })
                },
            )
            .optional()?
            .unwrap_or_default())
    }

    pub(in crate::workspace) fn current(
        db: &Connection,
        task: &str,
        sortie: &str,
    ) -> Result<Option<String>> {
        let last = Self::last(db, task, sortie)?;
        Ok(last.open.then(|| idle_key(sortie, last.finished, false)))
    }
}

fn idle_key(sortie: &str, finished: u64, resumed: bool) -> String {
    let episode = generated::limit_episode(sortie, "idle", finished);
    let prefix = if resumed {
        "worker-back"
    } else {
        "worker-idle"
    };
    format!("{prefix}-{}", crate::storage::digest(episode.as_bytes()))
}

impl WorkerIdle {
    pub(in crate::workspace) fn key(&self, sortie: &str) -> String {
        idle_key(sortie, self.finished_at, self.resumed)
    }

    pub(in crate::workspace) fn valid(&self, taken: &str, at: &str, last: &Episode) -> bool {
        if self.resumed {
            return last.open && last.finished == self.finished_at;
        }
        millis(taken).zip(millis(at)).is_some_and(|(t, n)| {
            generated::idle_alert(
                generated::Standing::Stalled,
                true,
                true,
                t,
                last.finished,
                self.finished_at,
                n,
            )
        })
    }
}

pub(super) struct Check<'a> {
    pub record: &'a Value,
    pub agent: Option<&'a overlord::Pane>,
    pub standing: generated::Standing,
    pub assigned: bool,
    pub registered: Option<&'a str>,
    pub sortie: &'a Value,
    pub comments: &'a Value,
    pub last: Episode,
}

impl Check<'_> {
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

    fn request(&self) -> Option<Value> {
        use generated::Standing::{Stalled, Working};
        let pane = self.agent?;
        let provider = pane.session_id.as_deref()?;
        let same = self.record["agent"] == pane.agent && self.registered == Some(provider);
        if !same || !self.assigned || (self.standing != Stalled && !self.last.open) {
            return None;
        }
        let sortie = self.sortie["id"].as_str()?;
        let taken = self.sortie["recorded_at"].as_str()?;
        let mut command = json!({
            "operation":"wait","task":self.record["task"],
            "expected":self.sortie["basis"],"sortie":sortie,
            "uncertain":true,"reason":"","resume_when":""
        });
        // A known terminal quota episode takes priority even on a repeated poll.
        let key = if let Some(limit) = Self::limit(pane).filter(|l| {
            pane.agent == "opencode" && l.qualifies(taken, self.standing, self.assigned, same)
        }) {
            let id = limit.notice_key(sortie);
            if named(self.comments, "id", &json!(id)).is_some() {
                return None;
            }
            command["worker_limit"] = json!(limit);
            id
        } else {
            let now =
                u64::try_from(time::OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000)
                    .ok()?;
            let finished = pane.task["finished_at"].as_u64().unwrap_or_default();
            let prior = self.last.finished;
            let begin = generated::idle_alert(
                self.standing,
                self.assigned,
                same,
                millis(taken)?,
                prior,
                finished,
                now,
            );
            let resumed = match self.standing {
                Working => pane.state == "working",
                Stalled => generated::later_turn(prior, finished, now),
                _ => false,
            };
            if !begin && !(self.last.open && resumed) {
                return None;
            }
            let idle = WorkerIdle {
                provider_session: provider.to_owned(),
                finished_at: if begin { finished } else { prior },
                resumed: !begin,
            };
            command["worker_idle"] = json!(idle);
            idle.key(sortie)
        };
        Some(json!({"key":key,"command":command}))
    }

    pub fn sync(&self, endpoint: &str, key: &Path) -> Result<()> {
        if let Some(request) = self.request() {
            client::json_call_timed(endpoint, key, "commands", Some(&request), 8)?;
        }
        Ok(())
    }
}
