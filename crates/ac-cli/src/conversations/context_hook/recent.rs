//! A local index over the prompt log. No workspace write or transcript access.
use super::{Connection, Env, Hook, Result, input_db, json, params};

pub(super) fn capture(db: &Connection, env: &Env, provider: &str, hook: &Hook) -> Result<()> {
    let Some(text) = &hook.prompt else {
        db.execute(
            "INSERT INTO input_gap(provider, session, checkout, goal, at) VALUES (?1, ?2, ?3, '', ?4)
             ON CONFLICT(provider, session, checkout, goal) DO UPDATE SET at=excluded.at",
            params![provider, hook.session, env.checkout, env.now],
        )?;
        return Err("missing prompt".into());
    };
    // A turn can carry several prompts. Keep every receipt, including an
    // indistinguishable repeat. Resolve its first copy in the same SQLite write.
    db.execute(
        "INSERT INTO input_event(session, turn, text, provider, checkout, source, at, repeat_of)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7,
           (SELECT min(id) FROM input_event
            WHERE session=?1 AND turn=?2 AND ?2<>'' AND text=?3 AND provider=?4
              AND checkout=?5 AND source IS ?6))",
        params![
            hook.session,
            hook.turn,
            text,
            provider,
            env.checkout,
            hook.transcript,
            env.now
        ],
    )?;
    Ok(())
}

pub(in crate::conversations) fn read_recent(cursor: &[&str]) -> Result<()> {
    let before = cursor.first().map(|s| s.parse::<i64>()).transpose()?;
    if before.is_some_and(|n| n <= 0) {
        return Err("Expected a positive cursor".into());
    }
    let dir = super::super::launcher::current_checkout()?;
    let checkout = dir.to_str().ok_or("Checkout path is not UTF-8")?;
    let mut db = input_db()
        .map_err(|e| format!("Capture unknown. Cannot read the local prompt log ({e})"))?;
    let tx = db.transaction()?;
    let upgraded = tx.column_exists(None, "input_event", "repeat_of")?;
    let (repeats, filter) = if upgraded {
        (
            "(SELECT count(*) FROM input_event r WHERE r.repeat_of=e.id)",
            "AND repeat_of IS NULL",
        )
    } else {
        ("NULL", "")
    };
    let mut stmt = tx.prepare(&format!(
        "SELECT id, session, turn, provider, checkout, source, at,
                substr(text,1,256), length(CAST(text AS BLOB)) > length(CAST(substr(text,1,256) AS BLOB)),
                {repeats}
         FROM input_event e WHERE checkout=?1 AND id < ?2 {filter}
         ORDER BY id DESC LIMIT 11"
    ))?;
    let mut entries = stmt
        .query_map(params![checkout, before.unwrap_or(i64::MAX)], |row| {
            Ok(json!({
                "id":row.get::<_, i64>(0)?, "session":row.get::<_, String>(1)?,
                "turn":row.get::<_, String>(2)?, "provider":row.get::<_, String>(3)?,
                "checkout":row.get::<_, String>(4)?, "source":row.get::<_, Option<String>>(5)?,
                "at":row.get::<_, Option<i64>>(6)?,
                "excerpt":row.get::<_, String>(7)?, "truncated":row.get::<_, bool>(8)?,
                "repeats":row.get::<_, Option<i64>>(9)?,
            }))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let next = (entries.len() > 10).then(|| entries[9]["id"].clone());
    entries.truncate(10);
    let gaps = if upgraded {
        Some(tx
        .prepare(
            "SELECT provider, session, at FROM input_gap WHERE checkout=?1 ORDER BY at DESC LIMIT 10",
        )?
        .query_map([checkout], |row| {
            Ok(json!({
                "provider":row.get::<_, String>(0)?, "session":row.get::<_, String>(1)?,
                "at":row.get::<_, i64>(2)?, "cause":"missing prompt"
            }))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?)
    } else {
        None
    };
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "checkout": checkout, "entries": entries, "next_before":next, "recent_gaps":gaps,
            "coverage":"Local prompt captures only, newest first. Missing hook calls and disconnected clients are unknown. Run ac conversations recent in the original checkout for its inputs.",
            "origin":"submitted prompt", "author":"unverified", "selection":"unknown",
            "authority":"none", "delivery":"unknown", "read":"unknown", "action":"unknown",
            "original":"ac conversations input SESSION ID [OFFSET]"
        }))?
    );
    Ok(())
}
