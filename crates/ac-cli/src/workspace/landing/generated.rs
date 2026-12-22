// Generated from journal/spec/Landing.lean.
/// Identity and CI checks are separated so translated sample products remain bounded.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn head_matches(reported: &str, head: &Option<String>) -> bool {
    *head == *(&Some(reported.to_owned()))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn current_test(head: &Option<String>, base: &Option<String>, tested_head: &Option<String>, tested_base: &Option<String>, tested_merge: &Option<String>) -> bool {
    (((head.is_some() && base.is_some()) && tested_merge.is_some()) && (*tested_head == *head)) && (*tested_base == *base)
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn merge_proven(ci: &Option<String>, head: &Option<String>, tested_head: &Option<String>, tested_base: &Option<String>, tested_merge: &Option<String>, merged_commit: &Option<String>) -> bool {
    merged_commit.is_none() || (((((*ci == *(&Some("success".to_owned()))) && head.is_some()) && (*tested_head == *head)) && tested_base.is_some()) && (*tested_merge == *merged_commit))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn ci_failure(conflict: bool, current: bool, ci: &Option<String>) -> bool {
    conflict || (current && (*ci == *(&Some("failure".to_owned()))))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn ci_success(current: bool, ci: &Option<String>) -> bool {
    current && (*ci == *(&Some("success".to_owned())))
}

/// Main must be green on its original push attempt, including the aggregate job.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn original_push(attempt: u64, job_attempt: u64) -> bool {
    (attempt == 1) && (job_attempt == 1)
}

/// Rerunning failed jobs can retain a successful docs job from the same run.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn docs_attempt(current: u64, job: u64) -> bool {
    (0 < job) && (job <= current)
}

/// Scan newest first. A stale or malformed decision supersedes earlier passes.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn review_slot(same_task: bool, same_report: bool, was_main: bool) -> bool {
    (same_task && same_report) && was_main
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn review_current(original: bool, same_receipt: bool, internal: bool, passing: bool, distinct_refs: bool) -> bool {
    (original && same_receipt) && (!(internal && passing) || distinct_refs)
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn blocks_landing(related: bool, superseded: bool, unanswered: bool, current: bool) -> bool {
    ((related && !superseded) && unanswered) && current
}

/// Workspace questions arrive in asked order. Only a later eligible decision on this report
/// replaces one. The commander's and main's decisions are folded separately.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn latest_decision(earlier: Option<bool>, same_report: bool, superseded: bool, eligible: bool, install_option: bool, approved: bool) -> Option<bool> {
    if ((same_report && !superseded) && eligible) && install_option {
        Some(approved)
    } else {
        earlier
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn capture_room(entries: u64) -> bool {
    entries < 4
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn captured_tree(expected: &Option<String>, actual: &Option<String>) -> bool {
    expected.is_none() || (*expected == *actual)
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn screen_path(web: bool, markdown: bool, workspace_test: bool) -> bool {
    (web && !markdown) && !workspace_test
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn screens_ready(web: bool, changed: Option<bool>) -> bool {
    !web || changed.is_some()
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn illustrated(changed: Option<bool>, attached: bool) -> bool {
    !(changed == Some(true)) || attached
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn decision_clear(pending: bool, screen: bool, requested: bool, approved: bool) -> bool {
    !pending && (!(screen || requested) || approved)
}

/// A current unanswered offer can preserve the original grace period, never approve a merge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MainChoice {
    Ignore,
    OpenOffer,
    Answered,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn main_choice(self_asked: bool, asked_as_main: bool, answered_as_main: bool, grounded: bool, quiet: bool, pending: bool) -> MainChoice {
    if ((self_asked && asked_as_main) && grounded) && quiet {
        if answered_as_main {
            MainChoice::Answered
        } else if pending {
            MainChoice::OpenOffer
        } else {
            MainChoice::Ignore
        }
    } else {
        MainChoice::Ignore
    }
}

/// A replacement carries a commander question only when it is also for the commander and, for an
/// installation question, asks the same report's exact install option again. Anything else, including
/// another head, leaves the original in force.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn carried_by(commander_successor: bool, install_question: bool, same_decision: bool) -> bool {
    commander_successor && (!install_question || same_decision)
}

/// An unanswered commander question leaves the decision to the commander unless the commander
/// settled it, or it belongs to an older report and was withdrawn. A stale question still counts.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn commander_unsettled(for_commander: bool, related: bool, answered: bool, settled: bool, this_report: bool, outstanding: bool) -> bool {
    (((for_commander && related) && !answered) && !settled) && (this_report || outstanding)
}

/// The commander's decision on this report wins. Otherwise main decides unless vetoed.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn install_decision(commander: Option<bool>, vetoed: bool, main: Option<bool>) -> Option<bool> {
    match commander {
        Some(choice) => Some(choice),
        None => {
            if vetoed {
                None
            } else {
                main
            }
        }
    }
}

/// The whole installation decision as land and the queue evaluate it. A commander hold, an
/// unsettled commander question or any recorded choice asks for a decision just as changed pixels and
/// a decision report do, and only the resulting choice can approve.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn install_clear(pending: bool, screen: bool, requested: bool, held: bool, unsettled: bool, commander: Option<bool>, main: Option<bool>) -> bool {
    decision_clear(pending, screen, (((requested || held) || unsettled) || commander.is_some()) || main.is_some(), install_decision(commander, held || unsettled, main) == Some(true))
}

/// A hold is itself a choice. Only an outstanding installation choice without
/// a pending question or a commander reservation belongs to main.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn needs_main_install(pending: bool, screen: bool, requested: bool, held: bool, unsettled: bool, commander: Option<bool>, main: Option<bool>) -> bool {
    ((((!pending && (screen || requested)) && !held) && !unsettled) && commander.is_none()) && main.is_none()
}

/// A parked decision waits only on the base it was integrated on. When main has moved past it,
/// it may re-enter the lane if its only blocker is main's missing choice and no other report already
/// waits for main's choice on the current base. A moved base is known only from local Git; an unknown
/// base keeps the wait. Re-entry builds a new integration, so no earlier approval applies to it.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn serial_parked(clear: bool, needs_main: bool, moved: bool, other_awaiting: bool) -> bool {
    !clear && !((needs_main && moved) && !other_awaiting)
}

/// Only a completed, stable external review with no main decision on it may yield its lane.
/// A first review also keeps the lane when a decision names other evidence.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn serial_review_wait(external: bool, absent: bool, stable: bool, current: bool, mergeable: bool, no_hold: bool) -> bool {
    ((((external && absent) && stable) && current) && mergeable) && no_hold
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Retirement {
    Close,
    Queued,
    Kept,
    Left,
    Unknown,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn retirement(identified: bool, on_main: Option<bool>, held: bool, current: bool, finished: bool) -> Retirement {
    if !identified {
        Retirement::Unknown
    } else {
        match on_main {
            None => Retirement::Unknown,
            Some(true) => {
                if held {
                    Retirement::Queued
                } else {
                    Retirement::Close
                }
            }
            Some(false) => {
                if current {
                    Retirement::Queued
                } else if finished {
                    Retirement::Left
                } else {
                    Retirement::Kept
                }
            }
        }
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn retirement_due(changed: bool, hold: bool, installing: bool, red: bool) -> bool {
    ((changed && !hold) && !installing) && !red
}

/// Only a question for the commander may replace one asked of the commander, open or answered,
/// so another actor cannot clear a pending or held decision by asking again.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn displaces_commander(replaces: bool, last_commander: bool, next_commander: bool) -> bool {
    (replaces && last_commander) && !next_commander
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn manual_clear(current_report: bool, decision: bool, same_base: bool, mergeable: bool, reviewed: bool, same_head: bool) -> bool {
    ((((current_report && decision) && same_base) && mergeable) && reviewed) && same_head
}

/// After exact request replay, only a matching authenticated receipt for the
/// original main's comment can stand across a handoff.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn review_replay(was_main: bool, authenticated: bool, same_actor: bool, same_key: bool, same_comment: bool, same_thread: bool) -> bool {
    ((((was_main && authenticated) && same_actor) && same_key) && same_comment) && same_thread
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn serial_entry(gate_passed: bool, unique: bool, mode: &Option<String>) -> bool {
    (gate_passed && unique) && ((*mode == *(&Some("routine".to_owned()))) || (*mode == *(&Some("decision".to_owned()))))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn serial_load(active: bool, ready: bool, fenced: bool) -> bool {
    active && (ready || fenced)
}

/// An installation reservation admits only its owner and must be unique.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn serial_turn(owner: bool, reservations: u64) -> bool {
    (reservations == 1) && owner
}

/// A current explicit choice buys one preflight, never readiness.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn serial_priority(ready: bool, clear: bool, approved: bool, current: bool) -> u64 {
    if ready {
        2
    } else if (clear && approved) && current {
        1
    } else {
        0
    }
}

/// A new check, screen receipt, installation fence or completed cleanup can unblock work.
/// The next pass must still select and authorize its own report.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn serial_rescan(check_changed: bool, captured: bool, fence_changed: bool, cleaned: bool) -> bool {
    ((check_changed || captured) || fence_changed) || cleaned
}

/// A recent request can defer only a fresh start, never an answer or a ready integration.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn serial_yield(priority: u64, age_seconds: u64) -> bool {
    (priority == 0) && (age_seconds < 90)
}

/// Deliveries use journal sequence and turn zero. A claim follows all deliveries
/// through the current sequence and breaks ties by durable claim order.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn serial_earlier(seq: u64, turn: u64, other: u64, prior: u64) -> bool {
    (seq < other) || ((seq == other) && (turn < prior))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn serial_prefer(parked: bool, empty: bool, priority: u64, previous: u64, earlier: bool) -> bool {
    !parked && ((empty || (previous < priority)) || ((priority == previous) && earlier))
}

/// A publication lane is claimed only below the limit: two, or one when the operator asks for a
/// single lane. A stale decision re-enters one at a time, counting one still being checked.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn serial_room(single: bool, reentry: bool, reentering: bool, held: u64) -> bool {
    (held < (if single {
        1
    } else {
        2
    })) && !(reentry && reentering)
}

/// A finished attempt or a hold without outstanding work gives up priority.
/// A saved decision replaces the snapshot separately.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn serial_release(finished: bool, hold: bool, in_flight: bool) -> bool {
    finished || (hold && !in_flight)
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn main_red(main_ci: &Option<String>) -> bool {
    *main_ci == *(&Some("failure".to_owned()))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn infra_failure(ci: &Option<String>) -> bool {
    ((*ci == *(&Some("cancelled".to_owned()))) || (*ci == *(&Some("startup_failure".to_owned())))) || (*ci == *(&Some("timed_out".to_owned())))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn test_failure(ci: &Option<String>) -> bool {
    *ci == *(&Some("failure".to_owned()))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn review_blocked(review: &Option<String>) -> bool {
    *review == *(&Some("blocker".to_owned()))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn review_passed(review: &Option<String>) -> bool {
    *review == *(&Some("pass".to_owned()))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn review_answered(choice: &Option<String>) -> bool {
    review_passed(choice) || review_blocked(choice)
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn rerun_allowed(attempts: u64) -> bool {
    attempts < 1
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn conflict_resume_allowed(rounds: u64) -> bool {
    rounds < 3
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn review_allowed(rounds: u64) -> bool {
    rounds < 2
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn continue_silence(same_revision: bool, utc_ordered: bool, tick_ordered: bool) -> bool {
    (same_revision && utc_ordered) && tick_ordered
}

/// Alternative review opens after twenty minutes of empty results on the same revision.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn alternative_review(same_revision: bool, all_empty: bool, elapsed_millis: u64) -> bool {
    (same_revision && all_empty) && (elapsed_millis >= 1200000)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    pub present: bool,
    pub matching: bool,
    pub failed: bool,
    pub tested: bool,
    pub merged: bool,
    pub installed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Open,
    Wait,
    Retry,
    Merge,
    Enqueue,
    Install,
    Done,
    Rerun,
}

/// A recorded rerun answers the failure CI now shows only when it names that run. Another run,
/// such as a rebuilt integration on a moved base, has had no rerun yet.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn rerun_asked(recorded: bool, same_run: bool) -> bool {
    recorded && same_run
}

/// Whether CI still shows the failure the recorded rerun was asked from: the asked attempt or an
/// earlier one, within half an hour of asking. A later attempt is the rerun's own result, and a rerun
/// still unseen after half an hour counts as spent. A request is never sent again, whatever its error,
/// since `gh` cannot tell a refusal from a lost reply: it can neither repeat the rerun nor hold the
/// report forever.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn rerun_waits(observed: u64, asked: u64, age_s: u64) -> bool {
    (observed <= asked) && (age_s < 1800)
}

/// A Verify failure as the ac queue acts on it: none, or a failure whose single same-tree rerun
/// is not asked yet (`fresh`), asked but not yet visible (`pending`), or already spent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    None,
    Fresh,
    Pending,
    Spent,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn failure(failed: bool, rerun_pending: bool, rerun_spent: bool) -> Failure {
    if !failed {
        Failure::None
    } else if rerun_pending {
        Failure::Pending
    } else if rerun_spent {
        Failure::Spent
    } else {
        Failure::Fresh
    }
}

/// A durable attempt supersedes all new integration work, even on restart.
/// A failed Verify run first reruns its failed jobs once on the same tree (`Failure`), then needs the
/// worker's repair and must not hold later reports.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn serial_action(held: bool, proven: bool, installed: bool, conflict: bool, blocker: bool, observed: bool, failed: Failure) -> Action {
    if held {
        if !proven {
            Action::Wait
        } else if installed {
            Action::Done
        } else {
            Action::Install
        }
    } else if conflict || blocker {
        Action::Retry
    } else if failed == Failure::Fresh {
        Action::Rerun
    } else if failed == Failure::Pending {
        Action::Wait
    } else if failed == Failure::Spent {
        Action::Retry
    } else if observed {
        Action::Wait
    } else {
        Action::Open
    }
}

/// The built-in GitHub adapter merges the exact head without an update round.
/// CI on the pull request already covers the merged result, so a changed head
/// retires the attempt and a red main freezes merges. Runner, install, cancel
/// and timeout are infra and rerun once on the same head; a test failure never
/// reruns and is reported with its run identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShaFacts {
    pub present: bool,
    pub merged: bool,
    pub installed: bool,
    pub merging: bool,
    pub conflict: bool,
    pub current: bool,
    pub main_red: bool,
    pub rerun_attempted: bool,
    pub review_blocked: bool,
    pub review_passed: bool,
    pub already_failing: bool,
    pub ci: Option<String>,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn sha_action(f: &ShaFacts) -> Action {
    if !f.present {
        Action::Open
    } else if f.merged {
        if f.installed {
            Action::Done
        } else {
            Action::Install
        }
    } else if f.merging {
        Action::Wait
    } else if f.conflict || f.review_blocked {
        Action::Retry
    } else if !f.review_passed || !f.current {
        Action::Wait
    } else if infra_failure(&f.ci) && !f.rerun_attempted {
        Action::Rerun
    } else if infra_failure(&f.ci) {
        Action::Retry
    } else if test_failure(&f.ci) && f.already_failing {
        Action::Wait
    } else if test_failure(&f.ci) {
        Action::Retry
    } else if f.main_red {
        Action::Wait
    } else if *(&f.ci) == *(&Some("success".to_owned())) {
        Action::Merge
    } else {
        Action::Wait
    }
}

/// A reported task whose repair the queue requested, or whose repair bound it reported spent,
/// returns to ready by main's rejection when nobody resumed it in time: five minutes, or an hour while
/// a slot is recorded for the task or held by its sortie's owner, since that worker may be repairing;
/// past the hour the slot is treated as abandoned. An automatic resume named for the task holds it for
/// three hours, since a live one assigns itself within seconds; landing still pursuing that report holds
/// it outright. The rejection keeps the report, its
/// checkpoint commit and the request.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn repair_grace_ms(starting: bool, held: bool) -> u64 {
    if starting {
        10800000
    } else if held {
        3600000
    } else {
        300000
    }
}

/// An automatic restart for the task whose start or reservation is under five minutes old may be
/// about to assign itself, however old the request is, so it only delays the handoff. A start time
/// that is not recorded is not recent: the three hours still reopen an abandoned holder.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn restarting_ms() -> u64 {
    300000
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn is_restarting(since_start_ms: Option<u64>) -> bool {
    match since_start_ms {
        Some(ms) => ms < restarting_ms(),
        None => false,
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn repair_handoff(reported: bool, requested: bool, progressing: bool, restarting: bool, grace_ms: u64, age_ms: u64) -> bool {
    (((reported && requested) && !progressing) && !restarting) && (grace_ms <= age_ms)
}

/// One run of the internal reviewer. `none` is no structured answer: the run failed, its
/// output was not JSON or it named no verdict. A verdict outside pass, blocker and unknown is no
/// answer either. For a recognized verdict, any blocked condition blocks the review.
/// Only a top-level pass with no blocked condition passes.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn reviewer_verdict(verdict: &Option<String>, condition_blocked: bool) -> Option<String> {
    if !(review_answered(verdict) || (*verdict == *(&Some("unknown".to_owned())))) {
        Some("unknown".to_owned())
    } else if review_blocked(verdict) || condition_blocked {
        Some("blocker".to_owned())
    } else if review_passed(verdict) {
        Some("pass".to_owned())
    } else {
        Some("unknown".to_owned())
    }
}

/// Internal and external review fill the one review slot shaAction reads: either blocker
/// blocks and only two passes pass.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn combine_review(internal: &Option<String>, external: &Option<String>) -> Option<String> {
    if review_blocked(internal) || review_blocked(external) {
        Some("blocker".to_owned())
    } else if review_passed(internal) && review_passed(external) {
        Some("pass".to_owned())
    } else {
        Some("unknown".to_owned())
    }
}

/// Queue policy qualification is an observation of the protected remote configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueFacts {
    pub present: bool,
    pub policy: bool,
    pub matching: bool,
    pub attempted: bool,
    pub merged: bool,
    pub verified: bool,
    pub installed: bool,
}

/// CI facts refer to the observed current base and the exact report head.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn action(f: &Facts) -> Action {
    if !f.present {
        Action::Open
    } else if !f.matching {
        Action::Wait
    } else if f.merged {
        if f.installed {
            Action::Done
        } else {
            Action::Install
        }
    } else if f.failed {
        Action::Retry
    } else if f.tested {
        Action::Merge
    } else {
        Action::Wait
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn queue_action(f: &QueueFacts, state: &Option<String>) -> Action {
    if !f.present {
        if f.attempted {
            Action::Wait
        } else {
            Action::Open
        }
    } else if !f.policy || !f.matching {
        Action::Wait
    } else if *state == *(&Some("unqueued".to_owned())) {
        if f.attempted {
            Action::Wait
        } else {
            Action::Enqueue
        }
    } else if *state == *(&Some("failed".to_owned())) {
        Action::Retry
    } else if ((*state == *(&Some("merged".to_owned()))) && f.merged) && f.verified {
        if f.installed {
            Action::Done
        } else {
            Action::Install
        }
    } else {
        Action::Wait
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn queue_unprotected(state: &Option<String>, attempted: bool, fenced: bool, conflict: bool) -> bool {
    ((((*state == *(&Some("queued".to_owned()))) || (*state == *(&Some("merged".to_owned())))) || (*state == *(&Some("failed".to_owned())))) && (!attempted || !fenced)) && !((((*state == *(&Some("failed".to_owned()))) && conflict) && !attempted) && !fenced)
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn release_fence(queue: bool, merged: bool, a: Action) -> bool {
    ((a == Action::Done) || (a == Action::Retry)) || (((a == Action::Wait) && !queue) && !merged)
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for MainChoice {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Ignore" => Self::Ignore,
            "OpenOffer" => Self::OpenOffer,
            "Answered" => Self::Answered,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Ignore => serde_json::json!(["Ignore"]),
            Self::OpenOffer => serde_json::json!(["OpenOffer"]),
            Self::Answered => serde_json::json!(["Answered"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Retirement {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Close" => Self::Close,
            "Queued" => Self::Queued,
            "Kept" => Self::Kept,
            "Left" => Self::Left,
            "Unknown" => Self::Unknown,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Close => serde_json::json!(["Close"]),
            Self::Queued => serde_json::json!(["Queued"]),
            Self::Kept => serde_json::json!(["Kept"]),
            Self::Left => serde_json::json!(["Left"]),
            Self::Unknown => serde_json::json!(["Unknown"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Facts {
    fn read(value: &serde_json::Value) -> Self {
        Self { present: crate::test_lean::Case::read(&value[0]), matching: crate::test_lean::Case::read(&value[1]), failed: crate::test_lean::Case::read(&value[2]), tested: crate::test_lean::Case::read(&value[3]), merged: crate::test_lean::Case::read(&value[4]), installed: crate::test_lean::Case::read(&value[5]) }
    }
    fn show(&self) -> serde_json::Value {
        serde_json::json!([crate::test_lean::Case::show(&self.present), crate::test_lean::Case::show(&self.matching), crate::test_lean::Case::show(&self.failed), crate::test_lean::Case::show(&self.tested), crate::test_lean::Case::show(&self.merged), crate::test_lean::Case::show(&self.installed)])
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Action {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Open" => Self::Open,
            "Wait" => Self::Wait,
            "Retry" => Self::Retry,
            "Merge" => Self::Merge,
            "Enqueue" => Self::Enqueue,
            "Install" => Self::Install,
            "Done" => Self::Done,
            "Rerun" => Self::Rerun,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Open => serde_json::json!(["Open"]),
            Self::Wait => serde_json::json!(["Wait"]),
            Self::Retry => serde_json::json!(["Retry"]),
            Self::Merge => serde_json::json!(["Merge"]),
            Self::Enqueue => serde_json::json!(["Enqueue"]),
            Self::Install => serde_json::json!(["Install"]),
            Self::Done => serde_json::json!(["Done"]),
            Self::Rerun => serde_json::json!(["Rerun"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Failure {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "None" => Self::None,
            "Fresh" => Self::Fresh,
            "Pending" => Self::Pending,
            "Spent" => Self::Spent,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::None => serde_json::json!(["None"]),
            Self::Fresh => serde_json::json!(["Fresh"]),
            Self::Pending => serde_json::json!(["Pending"]),
            Self::Spent => serde_json::json!(["Spent"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for ShaFacts {
    fn read(value: &serde_json::Value) -> Self {
        Self { present: crate::test_lean::Case::read(&value[0]), merged: crate::test_lean::Case::read(&value[1]), installed: crate::test_lean::Case::read(&value[2]), merging: crate::test_lean::Case::read(&value[3]), conflict: crate::test_lean::Case::read(&value[4]), current: crate::test_lean::Case::read(&value[5]), main_red: crate::test_lean::Case::read(&value[6]), rerun_attempted: crate::test_lean::Case::read(&value[7]), review_blocked: crate::test_lean::Case::read(&value[8]), review_passed: crate::test_lean::Case::read(&value[9]), already_failing: crate::test_lean::Case::read(&value[10]), ci: crate::test_lean::Case::read(&value[11]) }
    }
    fn show(&self) -> serde_json::Value {
        serde_json::json!([crate::test_lean::Case::show(&self.present), crate::test_lean::Case::show(&self.merged), crate::test_lean::Case::show(&self.installed), crate::test_lean::Case::show(&self.merging), crate::test_lean::Case::show(&self.conflict), crate::test_lean::Case::show(&self.current), crate::test_lean::Case::show(&self.main_red), crate::test_lean::Case::show(&self.rerun_attempted), crate::test_lean::Case::show(&self.review_blocked), crate::test_lean::Case::show(&self.review_passed), crate::test_lean::Case::show(&self.already_failing), crate::test_lean::Case::show(&self.ci)])
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for QueueFacts {
    fn read(value: &serde_json::Value) -> Self {
        Self { present: crate::test_lean::Case::read(&value[0]), policy: crate::test_lean::Case::read(&value[1]), matching: crate::test_lean::Case::read(&value[2]), attempted: crate::test_lean::Case::read(&value[3]), merged: crate::test_lean::Case::read(&value[4]), verified: crate::test_lean::Case::read(&value[5]), installed: crate::test_lean::Case::read(&value[6]) }
    }
    fn show(&self) -> serde_json::Value {
        serde_json::json!([crate::test_lean::Case::show(&self.present), crate::test_lean::Case::show(&self.policy), crate::test_lean::Case::show(&self.matching), crate::test_lean::Case::show(&self.attempted), crate::test_lean::Case::show(&self.merged), crate::test_lean::Case::show(&self.verified), crate::test_lean::Case::show(&self.installed)])
    }
}

#[cfg(test)]
#[rustfmt::skip]
pub fn rule(name: &str, args: &[serde_json::Value]) -> Option<serde_json::Value> {
    use crate::test_lean::Case;
    Some(match name {
        "head_matches" => head_matches(&<String>::read(&args[0]), &<Option<String>>::read(&args[1])).show(),
        "current_test" => current_test(&<Option<String>>::read(&args[0]), &<Option<String>>::read(&args[1]), &<Option<String>>::read(&args[2]), &<Option<String>>::read(&args[3]), &<Option<String>>::read(&args[4])).show(),
        "merge_proven" => merge_proven(&<Option<String>>::read(&args[0]), &<Option<String>>::read(&args[1]), &<Option<String>>::read(&args[2]), &<Option<String>>::read(&args[3]), &<Option<String>>::read(&args[4]), &<Option<String>>::read(&args[5])).show(),
        "ci_failure" => ci_failure(Case::read(&args[0]), Case::read(&args[1]), &<Option<String>>::read(&args[2])).show(),
        "ci_success" => ci_success(Case::read(&args[0]), &<Option<String>>::read(&args[1])).show(),
        "original_push" => original_push(Case::read(&args[0]), Case::read(&args[1])).show(),
        "docs_attempt" => docs_attempt(Case::read(&args[0]), Case::read(&args[1])).show(),
        "review_slot" => review_slot(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "review_current" => review_current(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4])).show(),
        "blocks_landing" => blocks_landing(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "latest_decision" => latest_decision(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4]), Case::read(&args[5])).show(),
        "capture_room" => capture_room(Case::read(&args[0])).show(),
        "captured_tree" => captured_tree(&<Option<String>>::read(&args[0]), &<Option<String>>::read(&args[1])).show(),
        "screen_path" => screen_path(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "screens_ready" => screens_ready(Case::read(&args[0]), Case::read(&args[1])).show(),
        "illustrated" => illustrated(Case::read(&args[0]), Case::read(&args[1])).show(),
        "decision_clear" => decision_clear(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "main_choice" => main_choice(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4]), Case::read(&args[5])).show(),
        "carried_by" => carried_by(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "commander_unsettled" => commander_unsettled(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4]), Case::read(&args[5])).show(),
        "install_decision" => install_decision(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "install_clear" => install_clear(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4]), Case::read(&args[5]), Case::read(&args[6])).show(),
        "needs_main_install" => needs_main_install(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4]), Case::read(&args[5]), Case::read(&args[6])).show(),
        "serial_parked" => serial_parked(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "serial_review_wait" => serial_review_wait(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4]), Case::read(&args[5])).show(),
        "retirement" => retirement(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4])).show(),
        "retirement_due" => retirement_due(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "displaces_commander" => displaces_commander(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "manual_clear" => manual_clear(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4]), Case::read(&args[5])).show(),
        "review_replay" => review_replay(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4]), Case::read(&args[5])).show(),
        "serial_entry" => serial_entry(Case::read(&args[0]), Case::read(&args[1]), &<Option<String>>::read(&args[2])).show(),
        "serial_load" => serial_load(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "serial_turn" => serial_turn(Case::read(&args[0]), Case::read(&args[1])).show(),
        "serial_priority" => serial_priority(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "serial_rescan" => serial_rescan(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "serial_yield" => serial_yield(Case::read(&args[0]), Case::read(&args[1])).show(),
        "serial_earlier" => serial_earlier(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "serial_prefer" => serial_prefer(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4])).show(),
        "serial_room" => serial_room(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "serial_release" => serial_release(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "main_red" => main_red(&<Option<String>>::read(&args[0])).show(),
        "infra_failure" => infra_failure(&<Option<String>>::read(&args[0])).show(),
        "test_failure" => test_failure(&<Option<String>>::read(&args[0])).show(),
        "review_blocked" => review_blocked(&<Option<String>>::read(&args[0])).show(),
        "review_passed" => review_passed(&<Option<String>>::read(&args[0])).show(),
        "review_answered" => review_answered(&<Option<String>>::read(&args[0])).show(),
        "rerun_allowed" => rerun_allowed(Case::read(&args[0])).show(),
        "conflict_resume_allowed" => conflict_resume_allowed(Case::read(&args[0])).show(),
        "review_allowed" => review_allowed(Case::read(&args[0])).show(),
        "continue_silence" => continue_silence(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "alternative_review" => alternative_review(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "rerun_asked" => rerun_asked(Case::read(&args[0]), Case::read(&args[1])).show(),
        "rerun_waits" => rerun_waits(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "failure" => failure(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "serial_action" => serial_action(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4]), Case::read(&args[5]), Case::read(&args[6])).show(),
        "sha_action" => sha_action(&<ShaFacts>::read(&args[0])).show(),
        "repair_grace_ms" => repair_grace_ms(Case::read(&args[0]), Case::read(&args[1])).show(),
        "restarting_ms" => restarting_ms().show(),
        "is_restarting" => is_restarting(Case::read(&args[0])).show(),
        "repair_handoff" => repair_handoff(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4]), Case::read(&args[5])).show(),
        "reviewer_verdict" => reviewer_verdict(&<Option<String>>::read(&args[0]), Case::read(&args[1])).show(),
        "combine_review" => combine_review(&<Option<String>>::read(&args[0]), &<Option<String>>::read(&args[1])).show(),
        "action" => action(&<Facts>::read(&args[0])).show(),
        "queue_action" => queue_action(&<QueueFacts>::read(&args[0]), &<Option<String>>::read(&args[1])).show(),
        "queue_unprotected" => queue_unprotected(&<Option<String>>::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "release_fence" => release_fence(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        _ => return None,
    })
}
