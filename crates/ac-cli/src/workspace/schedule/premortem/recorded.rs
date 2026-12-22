use super::{Connection, DEVICE, OptionalExtension, Result, Value, json};

pub(in crate::workspace::schedule) enum Latest {
    Sample(Value),
    Failed,
    None,
}

pub(in crate::workspace::schedule) fn failure(error: &str) -> (String, String) {
    (
        format!("Premortem sample failed: {error}"),
        json!({"failed":{"error":error}}).to_string(),
    )
}

pub(in crate::workspace::schedule) fn latest_attempt(db: &Connection) -> Result<Latest> {
    let result: Option<String> = db
        .query_row(
            "SELECT result FROM workspace_schedule_runs WHERE device=?1 AND finished_at IS NOT NULL ORDER BY due_at DESC LIMIT 1",
            [DEVICE],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    let Some(value) = result.and_then(|s| serde_json::from_str::<Value>(&s).ok()) else {
        return Ok(Latest::None);
    };
    if value["goals"].is_object() {
        Ok(Latest::Sample(value))
    } else if value["failed"].is_object() {
        Ok(Latest::Failed)
    } else {
        Ok(Latest::None)
    }
}

pub(in crate::workspace::schedule) fn latest(db: &Connection) -> Result<Option<Value>> {
    let mut statement = db.prepare(
        "SELECT result FROM workspace_schedule_runs WHERE device=?1 AND finished_at IS NOT NULL ORDER BY due_at DESC",
    )?;
    let mut rows = statement.query([DEVICE])?;
    while let Some(row) = rows.next()? {
        let Some(result) = row.get::<_, Option<String>>(0)? else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<Value>(&result) else {
            continue;
        };
        if value["goals"].is_object() {
            return Ok(Some(value));
        }
    }
    Ok(None)
}
