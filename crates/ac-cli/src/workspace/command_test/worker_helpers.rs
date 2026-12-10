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
