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
    #[serde(skip)]
    title_edit: Option<(u64, Option<String>)>,
}

pub fn title(placement: Option<&Placement>, mission: &Mission) -> String {
    let current = mission.current();
    match placement.and_then(|p| p.title_edit.as_ref()) {
        Some((revision, display)) => {
            generated::goal_title(*revision, current.revision, display, &current.title)
        }
        None => current.title.clone(),
    }
}

pub fn current(db: &Connection) -> Result<HashMap<String, Placement>> {
    let mut stmt = db.prepare(
        "SELECT json_extract(request,'$.command.mission'), key, json_extract(request,'$.command.area'),
                json_extract(request,'$.actor'), json_extract(request,'$.command.reason'),
                json_extract(request,'$.command.mission_revision'), json_extract(request,'$.command.display_title')
         FROM workspace_requests WHERE json_extract(request,'$.command.operation')='place_goal' ORDER BY sequence",
    )?;
    let mut placements = HashMap::<String, Placement>::new();
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let mission: String = row.get(0)?;
        let revision = row
            .get::<_, Option<i64>>(5)?
            .map(u64::try_from)
            .transpose()?;
        let title_edit = if generated::edits_title(revision) {
            let display = row.get(6)?;
            revision.map(|r| (r, display))
        } else {
            placements.remove(&mission).and_then(|p| p.title_edit)
        };
        placements.insert(
            mission,
            Placement {
                key: row.get(1)?,
                id: row.get(2)?,
                actor: row.get(3)?,
                reason: row.get(4)?,
                title_edit,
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
        mission_revision,
        display_title,
        reason,
    } = &request.command
    else {
        return Err("Expected a goal placement".into());
    };
    operations::nonblank(reason, "Placement reason")?;
    operations::nonblank(area, "Area ID")?;
    let goal: Mission = store::load(db, "SELECT document FROM missions WHERE id=?1", mission)?;
    if let Some(title) = display_title {
        operations::nonblank(title, "Display title")?;
    }
    if !generated::valid_title_edit(
        *mission_revision,
        goal.current().revision,
        display_title.is_some(),
    ) {
        return Err("A title edit requires the current mission_revision".into());
    }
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
