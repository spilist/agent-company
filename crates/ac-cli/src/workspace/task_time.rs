//! Task-open time derivation for `task-sources`.
//!
//! The worker places a captured prompt before the task by unix seconds.
//! Missing or invalid times stay unknown.

use serde_json::Value;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

pub(crate) fn timestamp(text: &str) -> Option<OffsetDateTime> {
    OffsetDateTime::parse(text, &Rfc3339).ok()
}

pub(crate) fn stamp(unix: i64) -> Option<String> {
    let at = OffsetDateTime::from_unix_timestamp(unix).ok()?;
    at.format(&Rfc3339).ok()
}

pub(crate) fn seconds(text: &str) -> Option<i64> {
    Some(timestamp(text)?.unix_timestamp())
}

/// The time the task opened, as unix seconds. Prefers the work interpretation
/// `recorded_at`, then the journal's first revision `recorded_at`, then the
/// earliest comment on the task thread. `None` means no usable time; callers
/// must surface `task_time_missing` and never fall back to now.
pub(crate) fn task_unix(view: &Value, task: &str) -> Option<i64> {
    if let Some(interp) = view["interpretations"].as_array()
        && let Some(found) = interp
            .iter()
            .find(|i| i["kind"].as_str() == Some("work") && i["object"].as_str() == Some(task))
        && let Some(text) = found["recorded_at"].as_str()
        && let Some(unix) = seconds(text)
    {
        return Some(unix);
    }
    if let Some(tasks) = view["journal"]["tasks"].as_array()
        && let Some(found) = tasks.iter().find(|t| t["id"].as_str() == Some(task))
        && let Some(rev) = found["revisions"].as_array().and_then(|r| r.first())
        && let Some(text) = rev["recorded_at"].as_str()
        && let Some(unix) = seconds(text)
    {
        return Some(unix);
    }
    if let Some(comments) = view["comments"].as_array() {
        let mut earliest: Option<i64> = None;
        for c in comments
            .iter()
            .filter(|c| c["thread"].as_str() == Some(task))
        {
            if let Some(text) = c["recorded_at"].as_str()
                && let Some(unix) = seconds(text)
                && earliest.is_none_or(|e: i64| unix < e)
            {
                earliest = Some(unix);
            }
        }
        return earliest;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_recorded_parses_unix_floor() {
        assert_eq!(seconds("2026-12-11T00:22:39.783Z"), Some(1796948559));
        assert_eq!(seconds("1970-01-01T00:00:01Z"), Some(1));
        assert_eq!(seconds("not a date"), None);
        assert_eq!(seconds("1970-01-01T09:00:01.500+09:00"), Some(1));
        assert_eq!(seconds("2026-02-29T00:00:00Z"), None);
    }

    #[test]
    fn task_unix_prefers_work_then_journal() {
        let v = json!({
            "threads": [{"id": "t1", "session": "main", "target": {"kind": "task", "id": "task-1"}}],
            "sessions": [{"id": "main", "provider_session": "prov-1"}],
            "work_sources": [],
            "interpretations": [{"kind": "work", "object": "task-1", "thread": "t9", "actor": "main", "recorded_at": "2026-12-11T00:22:39.783Z"}],
            "journal": {"tasks": [{"id": "task-1", "revisions": [{"recorded_at": "2026-12-10T21:11:06.774Z"}]}]},
            "comments": [],
        });
        assert_eq!(task_unix(&v, "task-1"), Some(1796948559));
        let open = json!({
            "threads": [{"id": "t1", "session": "main", "target": {"kind": "task", "id": "task-1"}}],
            "sessions": [{"id": "main", "provider_session": "prov-1"}],
            "work_sources": [],
            "interpretations": [],
            "journal": {"tasks": [{"id": "task-1", "revisions": [{"recorded_at": "2026-12-10T21:11:06.774Z"}]}]},
            "comments": [],
        });
        assert_eq!(task_unix(&open, "task-1"), Some(1796937066));
    }
}
