use super::{Result, client, generated, overlord, reclaim::named};
use crate::workspace::{task_time::timestamp, types::WorkerLimit};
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
        let Some(at) = timestamp(taken) else {
            return false;
        };
        let Ok(start) = u64::try_from(at.unix_timestamp_nanos() / 1_000_000) else {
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

pub(super) struct Check<'a> {
    pub record: &'a Value,
    pub agent: Option<&'a overlord::Pane>,
    pub facts: &'a generated::Facts,
    pub registered: Option<&'a str>,
    pub sortie: &'a Value,
    pub comments: &'a Value,
}

impl Check<'_> {
    fn request(&self) -> Option<Value> {
        let pane = self.agent?;
        let terminal = &pane.task["terminal"];
        let limit = WorkerLimit {
            kind: terminal["kind"].as_str()?.to_owned(),
            after_seq: terminal["after_seq"].as_u64()?,
            failed_at: terminal["failed_at"].as_u64()?,
            finished_at: pane.task["finished_at"].as_u64()?,
            retry_after_ms: terminal["retry_after_ms"].as_u64(),
            provider_session: pane.session_id.clone()?,
        };
        let same = pane.agent == "opencode" && pane.session_id.as_deref() == self.registered;
        if !limit.qualifies(
            self.sortie["recorded_at"].as_str()?,
            generated::stand(self.facts),
            self.facts.assigned,
            same,
        ) {
            return None;
        }
        let sortie = self.sortie["id"].as_str()?;
        let key = limit.notice_key(sortie);
        if named(self.comments, "id", &json!(key)).is_some() {
            return None;
        }
        Some(json!({"key":key,"command":{
            "operation":"wait","worker_limit":limit,"task":self.record["task"],
            "expected":self.sortie["basis"],"sortie":sortie,
            "uncertain":true,"reason":"","resume_when":""
        }}))
    }

    pub fn sync(&self, endpoint: &str, key: &Path) -> Result<()> {
        if self.record["agent"] == "opencode"
            && let Some(request) = self.request()
        {
            client::json_call_timed(endpoint, key, "commands", Some(&request), 8)?;
        }
        Ok(())
    }
}
