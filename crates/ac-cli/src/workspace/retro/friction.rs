use super::{Checkpoints, Connection, Result, in_window};

/// Only the first comment per task and cause counts. After the first window,
/// the body posted in the same transaction separates runs even within a second.
pub(super) fn lines(db: &Connection, start: &str, end: &str) -> Result<Vec<super::Item>> {
    let boundary = Checkpoints::read(db)?.comment;
    let mut query = db.prepare(
        "SELECT substr(t.target_key,6), c.id, c.body, c.recorded_at, c.sequence
         FROM workspace_comments c JOIN workspace_threads t ON t.id=c.thread
         WHERE t.target_key GLOB 'task:*' AND c.body GLOB 'ac:friction:*'
         ORDER BY c.sequence",
    )?;
    let mut rows = query.query([])?;
    let mut groups = std::collections::BTreeMap::new();
    let mut observed = std::collections::BTreeSet::new();
    while let Some(row) = rows.next()? {
        let body: String = row.get(2)?;
        let Some((cause, evidence)) = body["ac:friction:".len()..].split_once(char::is_whitespace)
        else {
            continue;
        };
        if cause.is_empty()
            || cause.len() > 48
            || !cause
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            || evidence.trim().is_empty()
        {
            continue;
        }
        let task: String = row.get(0)?;
        let at: String = row.get(3)?;
        let sequence: i64 = row.get(4)?;
        let after_body = boundary.map(|last| sequence > last);
        if after_body.is_none() && at[..19.min(at.len())] > end[..19] {
            continue;
        }
        let fresh = after_body.unwrap_or_else(|| in_window(&at, start, end));
        if cause != "none" {
            observed.insert(task.clone());
        }
        groups
            .entry(cause.to_owned())
            .or_insert_with(std::collections::BTreeMap::new)
            .entry(task)
            .or_insert((row.get::<_, String>(1)?, fresh));
    }
    let mut lines = Vec::new();
    for (cause, mut tasks) in groups {
        let label = if cause == "none" {
            tasks.retain(|task, _| !observed.contains(task));
            "마찰 없음"
        } else {
            &cause
        };
        if tasks.values().any(|(_, new)| *new) {
            let sources = tasks
                .iter()
                .map(|(task, (id, _))| format!("{task}/{id}"))
                .collect::<Vec<_>>();
            lines.push(super::Item(
                format!("{label} · 누적 {}건 · {}", tasks.len(), sources.join(", ")),
                serde_json::json!(tasks.values().map(|(id, _)| id).collect::<Vec<_>>()),
            ));
        }
    }
    Ok(lines)
}
