// Generated from workspace/schedule/spec/Schedule.lean.
pub const RULES: &str = "A periodic device is due once the clock reaches its next due time. A due device starts only when no run for it is dangling; a dangling run is uncertain and never refires. A finished run advances the next due by the stored interval. A duplicate record of the same due names the same run key and creates no second run. A restarted controller keeps the stored record, so a missed due fires once when no run is dangling or stays uncertain when one is. The goal premortem samples accepted work every three hours. An unpaused report waiting at least three hours gets one notice to main. An unpaused task still ready at two observations gets one pickup check after three hours from its current revision or matching rejection. The same running sortie observed at least three hours apart gets one progress check unless paused. Posting is not assessment.\n";

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn period() -> u64 {
    10800
}

/// A pickup or progress check continues only within its original phase and identity.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn same_observation(same_phase: bool, same_event: bool) -> bool {
    same_phase && same_event
}

/// Only rejection of this generation on this revision reopens pickup without a revision.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn dates_pickup(rejected: bool, same_revision: bool, same_generation: bool) -> bool {
    (rejected && same_revision) && same_generation
}

/// A progress check or report stays outstanding through a hold, delivery or receipt.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn risk(age: u64, paused: bool, told: bool, routed: bool) -> String {
    if paused {
        "paused".to_owned()
    } else if age < period() {
        "watching".to_owned()
    } else if told {
        "outstanding".to_owned()
    } else if routed {
        "notify".to_owned()
    } else {
        "awaiting route".to_owned()
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn follow_up(paused: bool, ready: bool, running: bool, step: &str) -> String {
    if paused {
        "Respect the recorded wait and check its release".to_owned()
    } else if ready && (*step == *(&"".to_owned())) {
        "Main to check pickup eligibility, available machines and slot holds before intervening".to_owned()
    } else if running {
        "Main to check progress with the owner against the original and verify consumer effect. This does not establish a stall".to_owned()
    } else if *step == *(&"".to_owned()) {
        "Main to verify scope, installation and judge handoff".to_owned()
    } else {
        step.to_owned()
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn include_goal(closed: bool, previously_open: bool, newly_outcome: bool) -> bool {
    (!closed || previously_open) || newly_outcome
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn departure(assessed: bool) -> String {
    if assessed {
        "assessed".to_owned()
    } else {
        "no longer current".to_owned()
    }
}

/// A due time has arrived once the clock reaches it.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn due(now: u64, next_due: u64) -> bool {
    next_due <= now
}

/// A run starts only when its due time arrived and no run for the device is dangling.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn should_start(is_due: bool, dangling: bool) -> bool {
    is_due && !dangling
}

/// A started-but-unfinished run is uncertain.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn uncertain(dangling: bool) -> bool {
    dangling
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn maximum_time() -> u64 {
    18446744073709551615
}

/// The next due after a finished run is the finish time plus the stored interval,
/// stopped at the largest time.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn next_due(finished: u64, interval: u64) -> u64 {
    if finished <= maximum_time().saturating_sub(interval) {
        finished.checked_add(interval).expect("a number past a u64")
    } else {
        maximum_time()
    }
}

/// The run a tick performs for a due device: start it and leave it dangling, or start
/// nothing when its due time is future or a run is already dangling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Start,
    Wait,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn act(is_due: bool, dangling: bool) -> Action {
    if should_start(is_due, dangling) {
        Action::Start
    } else {
        Action::Wait
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Action {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Start" => Self::Start,
            "Wait" => Self::Wait,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Start => serde_json::json!(["Start"]),
            Self::Wait => serde_json::json!(["Wait"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
pub fn rule(name: &str, args: &[serde_json::Value]) -> Option<serde_json::Value> {
    use crate::test_lean::Case;
    Some(match name {
        "period" => period().show(),
        "same_observation" => same_observation(Case::read(&args[0]), Case::read(&args[1])).show(),
        "dates_pickup" => dates_pickup(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "risk" => risk(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "follow_up" => follow_up(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), &<String>::read(&args[3])).show(),
        "include_goal" => include_goal(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "departure" => departure(Case::read(&args[0])).show(),
        "due" => due(Case::read(&args[0]), Case::read(&args[1])).show(),
        "should_start" => should_start(Case::read(&args[0]), Case::read(&args[1])).show(),
        "uncertain" => uncertain(Case::read(&args[0])).show(),
        "maximum_time" => maximum_time().show(),
        "next_due" => next_due(Case::read(&args[0]), Case::read(&args[1])).show(),
        "act" => act(Case::read(&args[0]), Case::read(&args[1])).show(),
        _ => return None,
    })
}
