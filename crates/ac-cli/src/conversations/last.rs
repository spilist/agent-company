use super::{Result, context_hook::tail_records};
use ac_agents::Agent;
use std::path::Path;

pub(crate) fn last_turn(agent: &dyn Agent, path: &Path) -> Result<Option<String>> {
    let (records, _) = tail_records(path)?;
    let mut current = Vec::new();
    for turn in agent.turns(&records).0 {
        if turn.origin == "assistant" {
            current.push(turn.text);
        } else {
            current.clear();
        }
    }
    if current.is_empty() {
        return Ok(None);
    }
    let joined = current.join("\n");
    let text: String = joined
        .chars()
        .rev()
        .take(32000)
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    Ok(Some(text))
}
