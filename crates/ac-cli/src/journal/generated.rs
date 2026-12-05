// Generated from journal/spec/Contract.lean and Emit.lean.
pub const RULES: &str = "Journal mutations check the expected task revision, sortie generation and mission revision inside the committing transaction.\n\n| Action | Allowed phases | Result | Required facts |\n|---|---|---|---|\n| Claim | Ready | Running; increment generation | mission |\n| Report | Running, Waiting, Reported | Reported | mission, owner, evidence |\n| Wait | Running, Waiting, Reported | Waiting | mission, owner |\n| Accept | Reported | Accepted | mission, consumer, report, evidence |\n| Reject | Reported | Ready; clear current sortie | mission, consumer, report, evidence |\n| Cancel | Ready, Running, Waiting, Reported | Cancelled; clear current sortie | mission |\n| Revise | Ready, Running, Waiting, Reported, Accepted, Cancelled | Ready; increment revision; clear current sortie | mission |\n\n- The expected mission revision must match the current mission.\n- The actor and sortie must match the current owner and generation.\n- The actor must be the consumer named in the current task revision.\n- The assessment must name the latest delivered report for this sortie and both current revisions.\n- Evidence must contain at least one nonblank reference and observation.\n";

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Ready,
    Running,
    Waiting,
    Reported,
    Accepted,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Claim,
    Report,
    Wait,
    Accept,
    Reject,
    Cancel,
    Revise,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct State {
    pub phase: Phase,
    pub revision: u64,
    pub generation: u64,
}

#[derive(Default)]
pub struct Facts {
    pub mission: bool,
    pub owner: bool,
    pub consumer: bool,
    pub report: bool,
    pub evidence: bool,
}

pub struct Transition {
    pub state: State,
    pub clear_owner: bool,
}

#[rustfmt::skip]
pub fn transition(state: State, action: Action, revision: u64, generation: u64, facts: Facts) -> Result<Transition, &'static str> {
    if state.revision != revision || state.generation != generation {
        return Err("Expected task revision and generation must match; read the task before issuing a new command.");
    }
    let (phase, advance_revision, advance_generation, clear_owner) = match action {
        Action::Claim => {
            if !matches!(state.phase, Phase::Ready) {
                return Err("The task phase must allow claim; inspect journal rules.");
            }
            if !facts.mission {
                return Err("The expected mission revision must match the current mission.");
            }
            (Phase::Running, false, true, false)
        }
        Action::Report => {
            if !matches!(state.phase, Phase::Running | Phase::Waiting | Phase::Reported) {
                return Err("The task phase must allow report; inspect journal rules.");
            }
            if !facts.mission {
                return Err("The expected mission revision must match the current mission.");
            }
            if !facts.owner {
                return Err("The actor and sortie must match the current owner and generation.");
            }
            if !facts.evidence {
                return Err("Evidence must contain at least one nonblank reference and observation.");
            }
            (Phase::Reported, false, false, false)
        }
        Action::Wait => {
            if !matches!(state.phase, Phase::Running | Phase::Waiting | Phase::Reported) {
                return Err("The task phase must allow wait; inspect journal rules.");
            }
            if !facts.mission {
                return Err("The expected mission revision must match the current mission.");
            }
            if !facts.owner {
                return Err("The actor and sortie must match the current owner and generation.");
            }
            (Phase::Waiting, false, false, false)
        }
        Action::Accept => {
            if !matches!(state.phase, Phase::Reported) {
                return Err("The task phase must allow accept; inspect journal rules.");
            }
            if !facts.mission {
                return Err("The expected mission revision must match the current mission.");
            }
            if !facts.consumer {
                return Err("The actor must be the consumer named in the current task revision.");
            }
            if !facts.report {
                return Err("The assessment must name the latest delivered report for this sortie and both current revisions.");
            }
            if !facts.evidence {
                return Err("Evidence must contain at least one nonblank reference and observation.");
            }
            (Phase::Accepted, false, false, false)
        }
        Action::Reject => {
            if !matches!(state.phase, Phase::Reported) {
                return Err("The task phase must allow reject; inspect journal rules.");
            }
            if !facts.mission {
                return Err("The expected mission revision must match the current mission.");
            }
            if !facts.consumer {
                return Err("The actor must be the consumer named in the current task revision.");
            }
            if !facts.report {
                return Err("The assessment must name the latest delivered report for this sortie and both current revisions.");
            }
            if !facts.evidence {
                return Err("Evidence must contain at least one nonblank reference and observation.");
            }
            (Phase::Ready, false, false, true)
        }
        Action::Cancel => {
            if !matches!(state.phase, Phase::Ready | Phase::Running | Phase::Waiting | Phase::Reported) {
                return Err("The task phase must allow cancel; inspect journal rules.");
            }
            if !facts.mission {
                return Err("The expected mission revision must match the current mission.");
            }
            (Phase::Cancelled, false, false, true)
        }
        Action::Revise => {
            if !matches!(state.phase, Phase::Ready | Phase::Running | Phase::Waiting | Phase::Reported | Phase::Accepted | Phase::Cancelled) {
                return Err("The task phase must allow revise; inspect journal rules.");
            }
            if !facts.mission {
                return Err("The expected mission revision must match the current mission.");
            }
            (Phase::Ready, true, false, true)
        }
    };
    Ok(Transition {
        state: State {
            phase,
            revision: state.revision.checked_add(u64::from(advance_revision)).ok_or("Task revision exhausted")?,
            generation: state.generation.checked_add(u64::from(advance_generation)).ok_or("Sortie generation exhausted")?,
        },
        clear_owner,
    })
}
