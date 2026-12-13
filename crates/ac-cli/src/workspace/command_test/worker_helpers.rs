use super::{Overlord, until};
use serde_json::Value;

pub(crate) fn worker_record(stand: &Overlord, task: &str) -> (Value, Value) {
    let created = until("worker window", || stand.posts(201).first().cloned());
    let record: Value = serde_json::from_str(created["record"].as_str().unwrap()).unwrap();
    assert_eq!(record["task"], task);
    (created, record)
}

pub(crate) fn worker_entry(stand: &Overlord) -> Value {
    until("worker entry", || {
        stand.posts(200).into_iter().find(|p| {
            p["text"]
                .as_str()
                .is_some_and(|s| s.contains(" worker enter ar-"))
        })
    })
}

pub(crate) fn assert_worker_taken(task: &Value, name: &str) {
    assert_eq!(task["state"]["phase"], "running");
    assert_eq!(task["state"]["generation"], 2);
    assert_eq!(
        task["sorties"].as_array().unwrap().last().unwrap()["owner"],
        name
    );
}

impl super::Stand {
    pub(super) fn quota_reply(&self) -> Option<Value> {
        if let Some(feed) = &self.quota {
            return feed();
        }
        let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
        let remaining = if self.quota_exhausted { 0 } else { 75 };
        Some(
            serde_json::json!({"accounts":[{"id":"codex:1a40d318853e04e906f7","provider":"codex","updated_at":now,"windows":[{"remaining":remaining}]}]}),
        )
    }
}

impl Overlord {
    pub(crate) fn quota_exhausted(&self, exhausted: bool) {
        self.0.lock().unwrap().quota_exhausted = exhausted;
    }
    pub(crate) fn quota_feed(&self, feed: impl Fn() -> Option<Value> + Send + 'static) {
        self.0.lock().unwrap().quota = Some(Box::new(feed));
    }
    pub(crate) fn quotas(&self, snapshot: Value) {
        self.quota_feed(move || Some(snapshot.clone()));
    }
}
