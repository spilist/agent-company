use super::{Result, context_hook::tail_records};
use ac_agents::Agent;
use std::path::Path;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

pub(crate) struct LastTurn {
    pub text: String,
    pub began: Option<String>,
}

pub(crate) fn last_turn(
    agent: &dyn Agent,
    path: &Path,
    rejection: &str,
) -> Result<Option<LastTurn>> {
    let (records, _) = tail_records(path)?;
    let mut current = Vec::new();
    let mut times = Vec::new();
    let mut rejected = false;
    for turn in agent.turns(&records).0 {
        let assistant = turn.origin == "assistant";
        let opens = !assistant && !turn.queued;
        rejected |= turn.feedback.contains(rejection);
        if opens || assistant && std::mem::take(&mut rejected) {
            current.clear();
        }
        if opens {
            times.clear();
            rejected = false;
        }
        times.push(turn.at);
        if assistant {
            current.push(turn.text);
        }
    }
    Ok((!current.is_empty()).then(|| LastTurn {
        text: current.join("\n"),
        began: earliest(times),
    }))
}

fn earliest(times: Vec<Option<String>>) -> Option<String> {
    let dated = times.into_iter().map(|at| {
        let at = at?;
        Some((OffsetDateTime::parse(&at, &Rfc3339).ok()?, at))
    });
    let dated: Vec<_> = dated.collect::<Option<_>>()?;
    dated.into_iter().min().map(|(_, at)| at)
}
