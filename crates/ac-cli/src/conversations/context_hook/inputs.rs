use super::{Result, STORE, state_root};
use rusqlite::{Connection, OpenFlags, params};
use serde_json::{Value, json};
use std::env;

pub fn read_inputs(session: &str, after: i64) -> Result<()> {
    let db = input_db()?;
    println!(
        "{}",
        serde_json::to_string_pretty(&input_page(&db, session, after)?)?
    );
    Ok(())
}

pub fn read_input(session: &str, id: i64, offset: usize) -> Result<()> {
    let db = input_db()?;
    println!(
        "{}",
        serde_json::to_string_pretty(&input_chunk(&db, session, id, offset)?)?
    );
    Ok(())
}

pub(super) fn input_db() -> Result<Connection> {
    let home = env::var_os("HOME").ok_or("HOME is unavailable")?;
    let state = state_root(&home);
    Ok(Connection::open_with_flags(
        state.join(STORE),
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?)
}

pub(super) fn input_page(db: &Connection, session: &str, after: i64) -> Result<Value> {
    if session.is_empty() || after < 0 {
        return Err("A session and a nonnegative cursor are required".into());
    }
    let mut stmt = db.prepare(
        "SELECT id, turn, substr(text,1,256), length(CAST(text AS BLOB)) > length(CAST(substr(text,1,256) AS BLOB)) FROM input_event WHERE session=?1 AND id>?2 ORDER BY id LIMIT 11",
    )?;
    let mut rows = stmt.query_map(params![session, after], |r| Ok(json!({"id":r.get::<_, i64>(0)?, "turn":r.get::<_, String>(1)?, "excerpt":r.get::<_, String>(2)?, "truncated":r.get::<_, bool>(3)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
    let more = rows.len() > 10;
    rows.truncate(10);
    let next = if more {
        rows.last().and_then(|row| row["id"].as_i64())
    } else {
        None
    };
    Ok(
        json!({"session":session,"membership":"unknown; consult the selected source lineage","entries":rows,"next_after":next}),
    )
}

pub(super) fn input_chunk(db: &Connection, session: &str, id: i64, offset: usize) -> Result<Value> {
    if session.is_empty() || id <= 0 {
        return Err("A session and positive input ID are required".into());
    }
    let text: String = db.query_row(
        "SELECT text FROM input_event WHERE session=?1 AND id=?2",
        params![session, id],
        |row| row.get(0),
    )?;
    let mut chars = text.chars().skip(offset);
    let chunk: String = chars.by_ref().take(1024).collect();
    let next = if chars.next().is_some() {
        offset.checked_add(1024)
    } else {
        None
    };
    Ok(
        json!({"session":session,"id":id,"offset_chars":offset,"text":chunk,"next_offset_chars":next,"membership":"unknown; consult the selected source lineage"}),
    )
}
