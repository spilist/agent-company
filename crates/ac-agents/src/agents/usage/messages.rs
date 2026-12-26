use super::{Record, Result, label};
use rusqlite::{Connection, params};
use serde_json::Value;

pub fn messages(
    db: &Connection,
    id: &str,
    offset: u64,
    mut emit: impl FnMut(u64, Record) -> Result<()>,
) -> Result<u64> {
    let mut last = offset;
    db.query_row("SELECT 1 FROM session WHERE id=?", [id], |_| Ok(()))?;
    let mut stmt = db.prepare("SELECT id,time_updated,data FROM message WHERE session_id=? AND time_updated>=? ORDER BY time_updated")?;
    let mut rows = stmt.query(params![id, offset as i64])?;
    while let Some(r) = rows.next()? {
        let updated = u64::try_from(r.get::<_, i64>(1)?)?;
        let m: Value = serde_json::from_str(&r.get::<_, String>(2)?)?;
        if m["role"] == "assistant" {
            let u = &m["tokens"];
            let provider = label(&m["providerID"]);
            let model = label(&m["modelID"]);
            let counts = [
                u["input"].as_u64(),
                u["cache"]["read"].as_u64(),
                u["cache"]["write"].as_u64(),
                u["output"].as_u64(),
            ];

            let at = m["time"]["completed"]
                .as_u64()
                .unwrap_or(if updated >= 100_000_000_000_000 {
                    updated / 1000
                } else {
                    updated
                });
            emit(
                at,
                Record::Message {
                    key: r.get(0)?,
                    model,
                    provider,
                    counts,
                    gap: false,
                    opens: Vec::new(),
                },
            )?;
        }
        last = updated;
    }
    Ok(last)
}
