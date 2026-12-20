use super::{Result, context_hook::tail_records};
use ac_agents::Agent;
use std::path::Path;

pub(crate) struct LastTurn {
    pub text: String,
    pub request: Option<String>,
}

pub(crate) fn last_turn(agent: &dyn Agent, path: &Path) -> Result<Option<LastTurn>> {
    let (records, _) = tail_records(path)?;
    let turns = agent.turns(&records).0;
    let request = turns.iter().rev().find_map(|turn| {
        let id = turn.request.as_ref()?;
        Some(crate::storage::digest(
            &serde_json::to_vec(&(id, &turn.text)).ok()?,
        ))
    });
    let mut current = Vec::new();
    for turn in turns {
        if turn.origin == "assistant" {
            current.push(turn.text);
        } else {
            current.clear();
        }
    }
    if current.is_empty() {
        return Ok(None);
    }
    Ok(Some(LastTurn {
        text: current.join("\n"),
        request,
    }))
}
