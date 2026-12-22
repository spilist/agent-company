use super::{Connection, Result, Value, json, retro};
use crate::journal::outcomes;
use crate::workspace::board::Goal;

pub(super) const PREFIX: &str = "outcome-";

fn event(mission: &str, work_key: &str) -> String {
    let basis = json!([mission, work_key]).to_string();
    format!("{PREFIX}{}", crate::storage::digest(basis.as_bytes()))
}

pub(super) fn sample(
    db: &Connection,
    goal: &Goal,
    revision: u64,
    main: Option<&str>,
    at: &str,
) -> Result<(String, Value)> {
    let event = event(&goal.mission, &goal.work_key);
    let key = format!("premortem-{event}");
    let told = db
        .prepare("SELECT 1 FROM workspace_comments WHERE id=?1")?
        .exists([&key])?;
    if let Some(thread) = main.filter(|_| !told) {
        let request = json!({"operation":"conclude_goal","mission":goal.mission,"mission_revision":revision,
            "work_key":goal.work_key,"outcome":"achieved or stopped","reason":"","evidence":[{"reference":"","observation":""}]});
        let body = format!(
            "Goal premortem {} · all work is finished ({} accepted, {} cancelled) and no outcome is recorded, so the goal stays open and counts toward the goal limit. Compare the result with the goal, then open the missing work or fill in and apply {request}",
            goal.mission, goal.met, goal.dropped,
        );
        retro::post(db, &key, thread, &body, at)?;
    }
    let state = if told || main.is_some() {
        "outstanding"
    } else {
        "awaiting route"
    };
    Ok((
        event,
        json!({"goal":goal.mission,"work_key":goal.work_key,"state":state,"notice":key}),
    ))
}

pub(super) fn live(db: &Connection, sample: Option<&Value>, found: &str) -> Result<bool> {
    let Some(mission) = sample.and_then(|s| s["unconcluded"][found]["goal"].as_str()) else {
        return Ok(false);
    };
    Ok(outcomes::awaiting(db, mission)?.is_some_and(|key| event(mission, &key) == found))
}
