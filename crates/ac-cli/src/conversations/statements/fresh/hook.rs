use rusqlite::{Connection, OpenFlags, params};
use std::{fs, path::Path, time::Duration};

#[derive(Debug, PartialEq, Eq)]
pub(super) struct HookRow {
    pub text: String,
    pub at: Option<i64>,
}

pub(super) struct HookData {
    pub rows: Vec<HookRow>,
    pub source_pairs: Vec<(String, String)>,
    pub null_source_rows: usize,
    pub gaps: i64,
}

fn table_columns(db: &Connection, table: &str) -> Result<Vec<String>, String> {
    let sql = format!("SELECT name FROM pragma_table_info('{table}')");
    let mut stmt = db.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

fn open_hook(path: &Path) -> Result<(Connection, bool), String> {
    let meta = fs::metadata(path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            "local prompt capture store is absent; later terminal inputs are unknown".to_owned()
        } else {
            format!("local prompt capture store could not be inspected ({e})")
        }
    })?;
    if !meta.is_file() {
        return Err("local prompt capture store is not a regular file".into());
    }
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("local prompt capture store could not be opened ({e})"))?;
    db.busy_timeout(Duration::from_secs(5))
        .map_err(|e| e.to_string())?;
    let columns = table_columns(&db, "input_event")?;
    if columns.is_empty()
        || !["session", "text", "provider", "source"]
            .iter()
            .all(|name| columns.iter().any(|column| column == name))
    {
        return Err(
            "local prompt capture store predates source capture; freshness is unknown".into(),
        );
    }
    let gap_columns = table_columns(&db, "input_gap")?;
    if !gap_columns.iter().any(|column| column == "session") {
        return Err(
            "local prompt capture store has no missing-prompt gap records; freshness is unknown"
                .into(),
        );
    }
    let has_at = columns.iter().any(|column| column == "at");
    Ok((db, has_at))
}

pub(super) fn read_hook(path: &Path, session: &str) -> Result<HookData, String> {
    let (db, has_at) = open_hook(path)?;
    let sql = if has_at {
        "SELECT text, provider, source, at FROM input_event WHERE session=?1 ORDER BY id"
    } else {
        "SELECT text, provider, source, NULL FROM input_event WHERE session=?1 ORDER BY id"
    };
    let mut stmt = db.prepare(sql).map_err(|e| e.to_string())?;
    let mapped = stmt
        .query_map(params![session], |row| {
            Ok((
                row.get::<_, Option<String>>(0)?.unwrap_or_default(),
                row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                row.get::<_, Option<String>>(2)?.unwrap_or_default(),
                row.get::<_, Option<i64>>(3)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut rows = Vec::new();
    let mut source_pairs: Vec<(String, String)> = Vec::new();
    let mut null_source_rows = 0usize;
    for row in mapped {
        let (text, provider, source, at) = row.map_err(|e| e.to_string())?;
        let provider = provider.trim().to_owned();
        let source = source.trim().to_owned();
        if provider.is_empty() || source.is_empty() {
            null_source_rows += 1;
        } else if !source_pairs.contains(&(provider.clone(), source.clone())) {
            source_pairs.push((provider, source));
        }
        rows.push(HookRow { text, at });
    }
    let gaps: i64 = db
        .query_row(
            "SELECT count(*) FROM input_gap WHERE session=?1",
            [session],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    Ok(HookData {
        rows,
        source_pairs,
        null_source_rows,
        gaps,
    })
}
