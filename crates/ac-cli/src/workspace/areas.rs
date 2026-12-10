//! The area each goal belongs to: the names come from `docs/Areas.yaml`, the placements from `place`.

use super::{Result, board::generated, types::*};
use rusqlite::{Connection, params};
use serde_json::{Value, json};

#[derive(serde::Deserialize)]
struct Areas {
    areas: Vec<Area>,
}

#[derive(serde::Deserialize)]
struct Area {
    id: String,
    name: String,
}

/// The id and name of each area in the repository's area file.
pub fn named() -> Vec<(String, String)> {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/Areas.yaml"
    ));
    serde_saphyr::from_str::<Areas>(source)
        .map(|areas| areas.areas.into_iter().map(|a| (a.id, a.name)).collect())
        .unwrap_or_default()
}

/// Each placed goal with its area, as the board rules read them.
pub fn claims(db: &Connection) -> Result<Vec<(String, String)>> {
    let mut statement = db.prepare("SELECT mission,area FROM workspace_areas ORDER BY mission")?;
    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Places a goal in one area, or moves it; the area must be one the area file names.
pub fn place(db: &Connection, request: &Request, at: &str) -> Result<Value> {
    let Command::Place {
        mission,
        area,
        reason,
    } = &request.command
    else {
        return Err("Not a place request".into());
    };
    super::operations::nonblank(reason, "Placement reason")?;
    let known: Vec<String> = named().into_iter().map(|(id, _)| id).collect();
    if !generated::area_named(area, &known) {
        return Err(format!("Area {area} is not named in docs/Areas.yaml").into());
    }
    let exists: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM missions WHERE id=?1)",
        [mission],
        |row| row.get(0),
    )?;
    if !exists {
        return Err(format!("Unknown goal {mission}").into());
    }
    let previous = claims(db)?
        .into_iter()
        .find_map(|(goal, area)| (goal == *mission).then_some(area));
    let record = json!({"mission":mission,"area":area,"previous":previous,"actor":request.actor,"reason":reason,"recorded_at":at});
    db.execute(
        "INSERT INTO workspace_areas(mission,area,document) VALUES (?1,?2,?3) ON CONFLICT(mission) DO UPDATE SET area=excluded.area,document=excluded.document",
        params![mission, area, record.to_string()],
    )?;
    Ok(record)
}
