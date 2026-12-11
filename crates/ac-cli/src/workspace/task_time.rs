//! Task-open time derivation for `task-sources`.
//!
//! The worker places a captured prompt before the task by unix seconds.
//! No chrono dependency: this file owns RFC3339 UTC parsing and the
//! work/journal/comment precedence. Callers must surface
//! `task_time_missing` when it returns `None` and never fall back to now.

use serde_json::Value;

/// Parse an RFC3339 UTC timestamp (e.g. `2026-12-11T00:22:39.783Z`) to unix
/// seconds, flooring sub-second. Returns `None` on any unexpected shape.
pub(crate) fn parse_recorded_to_unix(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    if bytes.len() < 20 || bytes[4] != b'-' || bytes[7] != b'-' || bytes[10] != b'T' {
        return None;
    }
    let year: i64 = text.get(0..4)?.parse().ok()?;
    let month: i64 = text.get(5..7)?.parse().ok()?;
    let day: i64 = text.get(8..10)?.parse().ok()?;
    let hour: i64 = text.get(11..13)?.parse().ok()?;
    let minute: i64 = text.get(14..16)?.parse().ok()?;
    let second: i64 = text.get(17..19)?.parse().ok()?;
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour >= 24
        || minute >= 60
        || second >= 60
    {
        return None;
    }
    // Days from civil (Howard Hinnant), then to unix seconds.
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe: i64 = y - era * 400;
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(days * 86400 + hour * 3600 + minute * 60 + second)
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
        && let Some(unix) = parse_recorded_to_unix(text)
    {
        return Some(unix);
    }
    if let Some(tasks) = view["journal"]["tasks"].as_array()
        && let Some(found) = tasks.iter().find(|t| t["id"].as_str() == Some(task))
        && let Some(rev) = found["revisions"].as_array().and_then(|r| r.first())
        && let Some(text) = rev["recorded_at"].as_str()
        && let Some(unix) = parse_recorded_to_unix(text)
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
                && let Some(unix) = parse_recorded_to_unix(text)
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
        assert_eq!(
            parse_recorded_to_unix("2026-12-11T00:22:39.783Z"),
            Some(1796948559)
        );
        assert_eq!(parse_recorded_to_unix("1970-01-01T00:00:01Z"), Some(1));
        assert_eq!(parse_recorded_to_unix("not a date"), None);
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
