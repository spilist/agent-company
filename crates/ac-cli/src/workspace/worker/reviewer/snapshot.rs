use super::{RunRecord, ledger, record};
use crate::workspace::types::Comment;
use serde_json::Value;
use std::path::Path;

pub(crate) fn snapshot_for(
    root: &Path,
    comments: &[Comment],
    threads: &[crate::workspace::board::ThreadView],
) -> Vec<RunRecord> {
    let visible: Vec<&str> = threads.iter().map(|t| t.thread.id.as_str()).collect();
    snapshot_records(root, comments, &visible)
}

pub(crate) fn snapshot_records(
    root: &Path,
    comments: &[Comment],
    visible_threads: &[&str],
) -> Vec<RunRecord> {
    let bodies: std::collections::HashMap<&str, &str> = comments
        .iter()
        .map(|comment| (comment.id.as_str(), comment.body.as_str()))
        .collect();
    let mut ledger: Vec<RunRecord> = ledger::list(root)
        .into_iter()
        .filter(|record| {
            visible_threads
                .iter()
                .any(|thread| *thread == record.thread)
        })
        .collect();
    for record in &mut ledger {
        if record.status != "succeeded" {
            continue;
        }
        let intact = ledger::get(root, &record.id)
            .ok()
            .flatten()
            .and_then(|stored| stored.result)
            .and_then(|result| {
                record::render_success(record, &result)
                    .ok()
                    .map(|(_, expected)| {
                        expected.iter().enumerate().all(|(index, body)| {
                            let key = if index == 0 {
                                record.id.clone()
                            } else {
                                format!("{}-p{}", record.id, index + 1)
                            };
                            bodies.get(key.as_str()) == Some(&body.as_str())
                        })
                    })
            })
            .unwrap_or(false);
        if !intact {
            record.status = "failed".into();
            record.reason = Some(record::INTEGRITY_REASON.into());
            record.comment = None;
        }
    }
    record::merge_records(ledger, comments, 50)
}

pub(crate) fn usage_records(root: &Path, since: u64, now: u64) -> Vec<Value> {
    ledger::list(root)
        .into_iter()
        .filter(|record| record.at >= since && record.at <= now)
        .take(100)
        .map(|record| serde_json::to_value(record).unwrap_or(Value::Null))
        .collect()
}

pub(crate) fn ledger_tag(root: &Path) -> String {
    ledger::tag(root)
}

pub(crate) fn worker_tag(root: &Path) -> String {
    format!(
        "{}{}",
        crate::workspace::worker::machines::tag(root),
        ledger_tag(root)
    )
}
