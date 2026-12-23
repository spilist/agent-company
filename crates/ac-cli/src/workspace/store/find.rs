use super::{Result, snapshot, task_view};
use crate::workspace::threads;
use serde_json::{Value, json};
use std::{collections::HashSet, path::Path};

const BEFORE: usize = 200;
const LENGTH: usize = 600;

fn around(body: &str, wanted: &[String]) -> Option<String> {
    let lower = body.to_lowercase();
    let at = wanted.iter().filter_map(|text| lower.find(text)).min()?;
    let start = lower[..at].chars().count().saturating_sub(BEFORE);
    Some(body.chars().skip(start).take(LENGTH).collect())
}

pub(in crate::workspace) fn find(root: &Path, viewer: &str, text: &str) -> Result<Value> {
    let wanted: Vec<String> = text
        .lines()
        .map(|line| line.trim().to_lowercase())
        .filter(|line| !line.is_empty())
        .collect();
    snapshot::read(root, |tx| {
        let viewer = Some(viewer);
        let said = task_view::comment_facts(tx, &threads::outline(tx)?, viewer)?;
        let mut statement = tx.prepare(
            "SELECT c.thread,c.id,c.actor,c.body,(SELECT a.body FROM workspace_amendments a
                 WHERE a.comment=c.id ORDER BY a.sequence DESC LIMIT 1)
             FROM workspace_comments c ORDER BY c.sequence",
        )?;
        let mut rows = statement.query([])?;
        let (mut found, mut matches) = (HashSet::new(), Vec::new());
        while let Some(row) = rows.next()? {
            let (thread, id) = (row.get_ref(0)?.as_str()?, row.get_ref(1)?.as_str()?);
            let Some(facts) = said.facts.get(thread).filter(|_| !found.contains(thread)) else {
                continue;
            };
            let actor = row.get_ref(2)?.as_str()?;
            if said.landing.contains(id)
                || task_view::is_dropped(viewer, facts.opened_by_commander, actor, id)
            {
                continue;
            }
            let bodies = [
                row.get_ref(4)?.as_str_or_null()?,
                row.get_ref(3)?.as_str_or_null()?,
            ];
            if let Some(text) = bodies
                .into_iter()
                .flatten()
                .find_map(|b| around(b, &wanted))
            {
                found.insert(thread.to_owned());
                matches.push(json!({"thread": thread, "id": id, "text": text}));
            }
        }
        Ok(json!({"matches": matches}))
    })
}
