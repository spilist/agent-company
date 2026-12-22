use super::{Result, context_hook::tail_records};
use ac_agents::Agent;
use std::path::Path;

pub(crate) struct LastTurn {
    pub text: String,
    /// When the oldest message of the turn was written, the prompt included.
    pub began: Option<String>,
}

/// What the assistant now stands by: its text since the last prompt, or since the last Stop answer
/// containing `rejection` if it has written anything after that. A Stop sent back for any other
/// reason, or a prompt that arrives before the turn ended, keeps the earlier text, which may not have been judged.
pub(crate) fn last_turn(
    agent: &dyn Agent,
    path: &Path,
    rejection: &str,
) -> Result<Option<LastTurn>> {
    let (records, _) = tail_records(path)?;
    let mut current = Vec::new();
    let mut began = None;
    let mut fresh = true;
    let mut rejected = false;
    for turn in agent.turns(&records).0 {
        let assistant = turn.origin == "assistant";
        let opens = !assistant && !turn.queued;
        rejected |= turn.feedback.contains(rejection);
        // The rejected text stands until the assistant writes something after it.
        if opens || assistant && std::mem::take(&mut rejected) {
            current.clear();
        }
        if opens || std::mem::take(&mut fresh) {
            began = turn.at;
            rejected &= !opens;
            fresh = false;
        }
        if assistant {
            current.push(turn.text);
        }
    }
    Ok((!current.is_empty()).then(|| LastTurn {
        text: current.join("\n"),
        began,
    }))
}
