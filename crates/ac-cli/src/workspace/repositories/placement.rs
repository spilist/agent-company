use super::generated;
use crate::{
    journal::{store, types::Mission},
    workspace::{Command, Request, Result, lifecycle, operations},
};
use rusqlite::Connection;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashMap;

#[derive(Debug, Serialize)]
pub struct Placement {
    pub id: String,
    key: String,
    actor: String,
    reason: String,
}

pub fn current(db: &Connection) -> Result<HashMap<String, Placement>> {
    let mut stmt = db.prepare(
        "SELECT json_extract(request,'$.command.mission'), key, json_extract(request,'$.command.area'),
                json_extract(request,'$.actor'), json_extract(request,'$.command.reason')
         FROM workspace_requests WHERE json_extract(request,'$.command.operation')='place_goal' ORDER BY sequence",
    )?;
    let mut placements = HashMap::new();
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        placements.insert(
            row.get(0)?,
            Placement {
                key: row.get(1)?,
                id: row.get(2)?,
                actor: row.get(3)?,
                reason: row.get(4)?,
            },
        );
    }
    Ok(placements)
}

pub fn place(db: &Connection, request: &Request) -> Result<Value> {
    let Command::PlaceGoal {
        mission,
        area,
        previous,
        reason,
    } = &request.command
    else {
        return Err("Expected a goal placement".into());
    };
    operations::nonblank(reason, "Placement reason")?;
    operations::nonblank(area, "Area ID")?;
    let goal: Mission = store::load(db, "SELECT document FROM missions WHERE id=?1", mission)?;
    let slug = generated::repository_of(&None, &goal.repository);
    let matches = super::exists(db, &slug)? && super::areas(&slug).iter().any(|a| &a.id == area);
    let placements = current(db)?;
    let unchanged = placements.get(mission).map(|p| &p.key) == previous.as_ref();
    if !generated::may_place(
        request.actor == "commander",
        lifecycle::main_session(db)?.as_ref() == Some(&request.actor),
        unchanged,
        matches,
    ) {
        return Err(format!("Commander or main must name the current placement key and one area listed in {slug}. Read goals and repositories again.").into());
    }
    Ok(json!({"mission":mission,"repository":slug,"area":area,"reason":reason}))
}
