// Generated from journal/spec/Contract.lean and Emit.lean.
pub const RULES: &str = "Journal mutations check the expected task revision, sortie generation and mission revision inside the committing transaction.\n\n| Action | Allowed phases | Result | Required facts |\n|---|---|---|---|\n| Claim | Ready | Running; increment generation | mission, other |\n| Report | Running, Waiting, Reported | Reported | mission, owner, unheld, evidence |\n| Wait | Running, Waiting, Reported | Waiting | mission, owner |\n| Handback | Running, Waiting | Ready; clear current sortie | mission, owner |\n| Accept | Reported | Accepted | mission, consumer, report, evidence, counterexample |\n| Reject | Reported | Ready; clear current sortie | mission, consumer, report, evidence |\n| Cancel | Ready, Running, Waiting, Reported | Cancelled; clear current sortie | mission |\n| Revise | Ready, Running, Waiting, Reported, Accepted, Cancelled | Ready; increment revision; clear current sortie | mission |\n| Resume | Waiting | Running; increment generation | mission, released |\n\n- The expected mission revision must match the current mission.\n- The actor and sortie must match the current owner and generation.\n- The actor must be the consumer named in the current task revision; when that consumer held the main role, only the current main, and a main that inherits the seat not for a report it delivered itself.\n- The assessment must name the latest delivered report for this sortie and both current revisions.\n- Evidence must contain at least one nonblank reference and observation.\n- Accept requires an evidence observation starting with 'Counterexample: <wrong outcome>' followed on the next line by 'Ruled out by <observed result>'. Match each numbered counterexample in the current requirements or name one if none is specified.\n- A waiting task resumes only when its latest wait names prerequisite tasks in after and each, with those of every earlier wait of the sortie, is accepted with the requirements, consumer and mission revision it had when named; otherwise its owner continues it, or main reassigns it; a wait without a recorded counterpart is a handback to ready.\n- A wait that names prerequisite tasks in after holds its sortie until each is accepted with the requirements, consumer and mission revision it had when named; until then its owner may wait again but not report.\n- The claimant is not the member whose unrecorded handback returned this task at the current revision; another member takes it, or a task revision reopens it.\n";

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
    Handback,
    Accept,
    Reject,
    Cancel,
    Revise,
    Resume,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Guard {
    Mission,
    Owner,
    Consumer,
    Report,
    Evidence,
    Counterexample,
    Released,
    Unheld,
    Other,
}

/// The facts a decision reads, one for each guard.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    pub mission: bool,
    pub owner: bool,
    pub consumer: bool,
    pub report: bool,
    pub evidence: bool,
    pub counterexample: bool,
    pub released: bool,
    pub unheld: bool,
    pub other: bool,
}

#[rustfmt::skip]
impl Facts {
    #[allow(dead_code)]
    pub fn get(&self, guard: Guard) -> bool {
        match guard {
            Guard::Mission => self.mission,
            Guard::Owner => self.owner,
            Guard::Consumer => self.consumer,
            Guard::Report => self.report,
            Guard::Evidence => self.evidence,
            Guard::Counterexample => self.counterexample,
            Guard::Released => self.released,
            Guard::Unheld => self.unheld,
            Guard::Other => self.other,
        }
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn addressed(observed: &[String], wrong: &str) -> bool {
    observed.iter().any(|candidate| *candidate == *wrong)
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn counterexamples_covered(required: &[String], observed: &[String]) -> bool {
    !observed.is_empty() && required.iter().all(|wrong| addressed(observed, wrong))
}

/// A wait names the tasks it depends on. It is released exactly when it names at least one and each
/// named task is accepted now with the requirements, consumer and mission revision it had when named: a
/// later change of any, a rejection or a cancellation withdraws the release.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn prerequisites_met(accepted: &[bool]) -> bool {
    !accepted.is_empty() && !accepted.contains(&false)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub action: Action,
    pub phases: Vec<Phase>,
    pub into: Phase,
    pub guards: Vec<Guard>,
    pub revision: bool,
    pub generation: bool,
    pub clear_owner: bool,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn action_rule(x: Action) -> Rule {
    match x {
        Action::Claim => Rule { action: Action::Claim, phases: vec![Phase::Ready], into: Phase::Running, guards: vec![Guard::Mission, Guard::Other], revision: false, generation: true, clear_owner: false },
        Action::Report => Rule { action: Action::Report, phases: vec![Phase::Running, Phase::Waiting, Phase::Reported], into: Phase::Reported, guards: vec![Guard::Mission, Guard::Owner, Guard::Unheld, Guard::Evidence], revision: false, generation: false, clear_owner: false },
        Action::Wait => Rule { action: Action::Wait, phases: vec![Phase::Running, Phase::Waiting, Phase::Reported], into: Phase::Waiting, guards: vec![Guard::Mission, Guard::Owner], revision: false, generation: false, clear_owner: false },
        Action::Handback => Rule { action: Action::Handback, phases: vec![Phase::Running, Phase::Waiting], into: Phase::Ready, guards: vec![Guard::Mission, Guard::Owner], revision: false, generation: false, clear_owner: true },
        Action::Accept => Rule { action: Action::Accept, phases: vec![Phase::Reported], into: Phase::Accepted, guards: vec![Guard::Mission, Guard::Consumer, Guard::Report, Guard::Evidence, Guard::Counterexample], revision: false, generation: false, clear_owner: false },
        Action::Reject => Rule { action: Action::Reject, phases: vec![Phase::Reported], into: Phase::Ready, guards: vec![Guard::Mission, Guard::Consumer, Guard::Report, Guard::Evidence], revision: false, generation: false, clear_owner: true },
        Action::Cancel => Rule { action: Action::Cancel, phases: vec![Phase::Ready, Phase::Running, Phase::Waiting, Phase::Reported], into: Phase::Cancelled, guards: vec![Guard::Mission], revision: false, generation: false, clear_owner: true },
        Action::Revise => Rule { action: Action::Revise, phases: vec![Phase::Ready, Phase::Running, Phase::Waiting, Phase::Reported, Phase::Accepted, Phase::Cancelled], into: Phase::Ready, guards: vec![Guard::Mission], revision: true, generation: false, clear_owner: true },
        Action::Resume => Rule { action: Action::Resume, phases: vec![Phase::Waiting], into: Phase::Running, guards: vec![Guard::Mission, Guard::Released], revision: false, generation: true, clear_owner: false },
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn wait_action(reported: bool, recorded: bool, uncertain: bool, handbacks: u64) -> Action {
    if (recorded || uncertain) || ((0 < handbacks) && !reported) {
        Action::Wait
    } else {
        Action::Handback
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Copy, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct State {
    pub phase: Phase,
    pub revision: u64,
    pub generation: u64,
}

/// The largest revision or generation the journal stores.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn limit() -> u64 {
    18446744073709551615
}

/// The number after a Action.rule has or has not advanced it; none when it has no next.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn bump(n: u64, advances: bool) -> Option<u64> {
    if advances {
        if n < limit() {
            Some(n.checked_add(1).expect("a number past a u64"))
        } else {
            None
        }
    } else {
        Some(n)
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn tokens_match(s: &State, revision: u64, generation: u64) -> bool {
    (s.revision == revision) && (s.generation == generation)
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn advance(s: &State, action: Action) -> Option<State> {
    match (bump(s.revision, (&action_rule(action)).revision), bump(s.generation, (&action_rule(action)).generation)) {
        (Some(revision), Some(generation)) => Some(State { phase: (&action_rule(action)).into, revision, generation }),
        (_, _) => None,
    }
}

/// Why a command is refused, in the order the journal says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Tokens,
    Phase,
    Guard(Guard),
    Revision,
    Generation,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn first_missing(action: Action, facts: &Facts) -> Option<Guard> {
    (&(&action_rule(action)).guards).iter().find(|&&g| !facts.get(g)).cloned()
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn refusal(s: &State, action: Action, matching: bool, missing: Option<Guard>) -> Option<Refusal> {
    if !matching {
        Some(Refusal::Tokens)
    } else if !(&(&action_rule(action)).phases).contains(&s.phase) {
        Some(Refusal::Phase)
    } else {
        match missing {
            Some(missing_1) => Some(Refusal::Guard(missing_1)),
            None => {
                match (bump(s.revision, (&action_rule(action)).revision), bump(s.generation, (&action_rule(action)).generation)) {
                    (None, _) => Some(Refusal::Revision),
                    (Some(_), None) => Some(Refusal::Generation),
                    (Some(_), Some(_)) => None,
                }
            }
        }
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn guard_meaning(x: Guard) -> String {
    match x {
        Guard::Mission => "The expected mission revision must match the current mission.".to_owned(),
        Guard::Owner => "The actor and sortie must match the current owner and generation.".to_owned(),
        Guard::Consumer => "The actor must be the consumer named in the current task revision; when that consumer held the main role, only the current main, and a main that inherits the seat not for a report it delivered itself.".to_owned(),
        Guard::Report => "The assessment must name the latest delivered report for this sortie and both current revisions.".to_owned(),
        Guard::Evidence => "Evidence must contain at least one nonblank reference and observation.".to_owned(),
        Guard::Counterexample => "Accept requires an evidence observation starting with 'Counterexample: <wrong outcome>' followed on the next line by 'Ruled out by <observed result>'. Match each numbered counterexample in the current requirements or name one if none is specified.".to_owned(),
        Guard::Released => "A waiting task resumes only when its latest wait names prerequisite tasks in after and each, with those of every earlier wait of the sortie, is accepted with the requirements, consumer and mission revision it had when named; otherwise its owner continues it, or main reassigns it; a wait without a recorded counterpart is a handback to ready.".to_owned(),
        Guard::Unheld => "A wait that names prerequisite tasks in after holds its sortie until each is accepted with the requirements, consumer and mission revision it had when named; until then its owner may wait again but not report.".to_owned(),
        Guard::Other => "The claimant is not the member whose unrecorded handback returned this task at the current revision; another member takes it, or a task revision reopens it.".to_owned(),
    }
}

/// The word a refusal names an action by.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn action_word(x: Action) -> String {
    match x {
        Action::Claim => "claim".to_owned(),
        Action::Report => "report".to_owned(),
        Action::Wait => "wait".to_owned(),
        Action::Handback => "handback".to_owned(),
        Action::Accept => "accept".to_owned(),
        Action::Reject => "reject".to_owned(),
        Action::Cancel => "cancel".to_owned(),
        Action::Revise => "revise".to_owned(),
        Action::Resume => "resume".to_owned(),
    }
}

/// What the actor is told when a command is refused.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn refusal_message(refused: Refusal, action: Action) -> String {
    match refused {
        Refusal::Tokens => "Expected task revision and generation must match; read the task before issuing a new command.".to_owned(),
        Refusal::Phase => [["The task phase must allow ".to_owned(), action_word(action)].concat(), "; inspect journal rules.".to_owned()].concat(),
        Refusal::Guard(missing) => guard_meaning(missing),
        Refusal::Revision => "Task revision exhausted".to_owned(),
        Refusal::Generation => "Sortie generation exhausted".to_owned(),
    }
}

/// Work that no longer changes: accepted by its consumer or cancelled.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn finished(x: Phase) -> bool {
    match x {
        Phase::Accepted => true,
        Phase::Cancelled => true,
        _ => false,
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn work_finished(work: &[Phase]) -> bool {
    work.iter().all(|&a| finished(a))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GoalOutcome {
    Achieved,
    Stopped,
    Legacy,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn goal_closed(outcome: Option<GoalOutcome>, work: &[Phase]) -> bool {
    outcome.is_some() && work_finished(work)
}

/// Whether a new goal may open below the open-goal WIP limit: only while the open count is
/// below the limit. Work under an existing goal is not a new goal and is not gated by this.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn wip_room(open_count: u64, max_open: u64) -> bool {
    open_count < max_open
}

/// A recorded ended worker grant can recover its task route only if no later assignment
/// supersedes the end. The identity and scoped grant are facts read from the store.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn recover_worker_route(worker: bool, scope_matches: bool, ended: bool, later_assignment: bool) -> bool {
    ((worker && scope_matches) && ended) && !later_assignment
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Phase {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Ready" => Self::Ready,
            "Running" => Self::Running,
            "Waiting" => Self::Waiting,
            "Reported" => Self::Reported,
            "Accepted" => Self::Accepted,
            "Cancelled" => Self::Cancelled,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Ready => serde_json::json!(["Ready"]),
            Self::Running => serde_json::json!(["Running"]),
            Self::Waiting => serde_json::json!(["Waiting"]),
            Self::Reported => serde_json::json!(["Reported"]),
            Self::Accepted => serde_json::json!(["Accepted"]),
            Self::Cancelled => serde_json::json!(["Cancelled"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Action {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Claim" => Self::Claim,
            "Report" => Self::Report,
            "Wait" => Self::Wait,
            "Handback" => Self::Handback,
            "Accept" => Self::Accept,
            "Reject" => Self::Reject,
            "Cancel" => Self::Cancel,
            "Revise" => Self::Revise,
            "Resume" => Self::Resume,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Claim => serde_json::json!(["Claim"]),
            Self::Report => serde_json::json!(["Report"]),
            Self::Wait => serde_json::json!(["Wait"]),
            Self::Handback => serde_json::json!(["Handback"]),
            Self::Accept => serde_json::json!(["Accept"]),
            Self::Reject => serde_json::json!(["Reject"]),
            Self::Cancel => serde_json::json!(["Cancel"]),
            Self::Revise => serde_json::json!(["Revise"]),
            Self::Resume => serde_json::json!(["Resume"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Guard {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Mission" => Self::Mission,
            "Owner" => Self::Owner,
            "Consumer" => Self::Consumer,
            "Report" => Self::Report,
            "Evidence" => Self::Evidence,
            "Counterexample" => Self::Counterexample,
            "Released" => Self::Released,
            "Unheld" => Self::Unheld,
            "Other" => Self::Other,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Mission => serde_json::json!(["Mission"]),
            Self::Owner => serde_json::json!(["Owner"]),
            Self::Consumer => serde_json::json!(["Consumer"]),
            Self::Report => serde_json::json!(["Report"]),
            Self::Evidence => serde_json::json!(["Evidence"]),
            Self::Counterexample => serde_json::json!(["Counterexample"]),
            Self::Released => serde_json::json!(["Released"]),
            Self::Unheld => serde_json::json!(["Unheld"]),
            Self::Other => serde_json::json!(["Other"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Facts {
    fn read(value: &serde_json::Value) -> Self {
        Self { mission: crate::test_lean::Case::read(&value[0]), owner: crate::test_lean::Case::read(&value[1]), consumer: crate::test_lean::Case::read(&value[2]), report: crate::test_lean::Case::read(&value[3]), evidence: crate::test_lean::Case::read(&value[4]), counterexample: crate::test_lean::Case::read(&value[5]), released: crate::test_lean::Case::read(&value[6]), unheld: crate::test_lean::Case::read(&value[7]), other: crate::test_lean::Case::read(&value[8]) }
    }
    fn show(&self) -> serde_json::Value {
        serde_json::json!([self.mission, self.owner, self.consumer, self.report, self.evidence, self.counterexample, self.released, self.unheld, self.other])
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Rule {
    fn read(value: &serde_json::Value) -> Self {
        Self { action: crate::test_lean::Case::read(&value[0]), phases: crate::test_lean::Case::read(&value[1]), into: crate::test_lean::Case::read(&value[2]), guards: crate::test_lean::Case::read(&value[3]), revision: crate::test_lean::Case::read(&value[4]), generation: crate::test_lean::Case::read(&value[5]), clear_owner: crate::test_lean::Case::read(&value[6]) }
    }
    fn show(&self) -> serde_json::Value {
        serde_json::json!([crate::test_lean::Case::show(&self.action), crate::test_lean::Case::show(&self.phases), crate::test_lean::Case::show(&self.into), crate::test_lean::Case::show(&self.guards), crate::test_lean::Case::show(&self.revision), crate::test_lean::Case::show(&self.generation), crate::test_lean::Case::show(&self.clear_owner)])
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for State {
    fn read(value: &serde_json::Value) -> Self {
        Self { phase: crate::test_lean::Case::read(&value[0]), revision: crate::test_lean::Case::read(&value[1]), generation: crate::test_lean::Case::read(&value[2]) }
    }
    fn show(&self) -> serde_json::Value {
        serde_json::json!([crate::test_lean::Case::show(&self.phase), crate::test_lean::Case::show(&self.revision), crate::test_lean::Case::show(&self.generation)])
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Refusal {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Tokens" => Self::Tokens,
            "Phase" => Self::Phase,
            "Guard" => Self::Guard(crate::test_lean::Case::read(&value[1])),
            "Revision" => Self::Revision,
            "Generation" => Self::Generation,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Tokens => serde_json::json!(["Tokens"]),
            Self::Phase => serde_json::json!(["Phase"]),
            Self::Guard(a0) => serde_json::json!(["Guard", crate::test_lean::Case::show(a0)]),
            Self::Revision => serde_json::json!(["Revision"]),
            Self::Generation => serde_json::json!(["Generation"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for GoalOutcome {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Achieved" => Self::Achieved,
            "Stopped" => Self::Stopped,
            "Legacy" => Self::Legacy,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Achieved => serde_json::json!(["Achieved"]),
            Self::Stopped => serde_json::json!(["Stopped"]),
            Self::Legacy => serde_json::json!(["Legacy"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
pub fn rule(name: &str, args: &[serde_json::Value]) -> Option<serde_json::Value> {
    use crate::test_lean::Case;
    Some(match name {
        "addressed" => addressed(&<Vec<String>>::read(&args[0]), &<String>::read(&args[1])).show(),
        "counterexamples_covered" => counterexamples_covered(&<Vec<String>>::read(&args[0]), &<Vec<String>>::read(&args[1])).show(),
        "prerequisites_met" => prerequisites_met(&<Vec<bool>>::read(&args[0])).show(),
        "action_rule" => action_rule(Case::read(&args[0])).show(),
        "wait_action" => wait_action(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "limit" => limit().show(),
        "bump" => bump(Case::read(&args[0]), Case::read(&args[1])).show(),
        "tokens_match" => tokens_match(&<State>::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "advance" => advance(&<State>::read(&args[0]), Case::read(&args[1])).show(),
        "first_missing" => first_missing(Case::read(&args[0]), &<Facts>::read(&args[1])).show(),
        "refusal" => refusal(&<State>::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "guard_meaning" => guard_meaning(Case::read(&args[0])).show(),
        "action_word" => action_word(Case::read(&args[0])).show(),
        "refusal_message" => refusal_message(Case::read(&args[0]), Case::read(&args[1])).show(),
        "finished" => finished(Case::read(&args[0])).show(),
        "work_finished" => work_finished(&<Vec<Phase>>::read(&args[0])).show(),
        "goal_closed" => goal_closed(Case::read(&args[0]), &<Vec<Phase>>::read(&args[1])).show(),
        "wip_room" => wip_room(Case::read(&args[0]), Case::read(&args[1])).show(),
        "recover_worker_route" => recover_worker_route(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        _ => return None,
    })
}
