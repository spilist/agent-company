// Generated from journal/spec/Worker.lean.
use crate::journal::generated::{Phase, bump, limit};
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn cron_quiet(live: bool, unknown: bool) -> bool {
    !live && !unknown
}

/// Whether one cron slot may still be working on one task. `gone`: its turn's process group is
/// proven empty. `tracked`: the slot recorded which sorties preceded its turn. `named`: the task was
/// handed to or written by the turn, or its handoff branch is checked out in the slot. `recording`:
/// the turn has been seen recording its writes. `later`: the task's sortie did not exist at launch.
/// `fresh`: its take is recent enough that a member may not have reached the handoff branch.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn cron_covers(gone: bool, tracked: bool, named: bool, recording: bool, later: bool, fresh: bool) -> bool {
    !gone && ((!tracked || named) || ((!recording && later) && fresh))
}

/// Whether a wake may offer a session the judgement of a report. `owes`: the board reads the
/// assessment as this session's now and `judges` admits it; `granted`: it holds live `assess` authority
/// on the task; `own`: it delivered the report itself.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn cron_judge(owes: bool, granted: bool, own: bool) -> bool {
    (owes && granted) && !own
}

/// Hold the admission lock during the bounded wait for group registration.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn cron_hold(registered: bool, expired: bool) -> bool {
    !registered && !expired
}

/// Whether this wake may launch. `stopped` counts the work already clear of every slot that may be
/// on it, owned stopped tasks and reports to judge, so only `ready` tasks are weighed against launches still too young to have taken one.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn cron_admit(stopped: u64, ready: u64, pending: u64) -> bool {
    (0 < stopped) || (pending < ready)
}

/// Called only after validating the slot record and observing process activity.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn cron_release(group_busy: bool, tree_busy: bool) -> bool {
    !group_busy && !tree_busy
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn cron_return(running: bool, waiting: bool) -> bool {
    !running && !waiting
}

/// `answered`: the server found an unread message that may continue the wait.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn cron_resume(running: bool, waiting: bool, answered: bool) -> bool {
    running || (waiting && answered)
}

/// Trust is granted only by recorded consent for this machine and agent. A pre-existing entry is never owned by ac, and revocation removes only an entry ac previously added.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn trust_add(consented: bool, present: bool) -> bool {
    consented && !present
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn trust_remove(consented: bool, owned: bool, unchanged: bool) -> bool {
    (!consented && owned) && unchanged
}

/// A waiting sortie or explicitly requested reported repair may be restarted only after an authorized newer message, once its old worker is gone. A registered next name is not retried.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn resume(eligible: bool, newer: bool, held: bool, registered: bool) -> bool {
    ((eligible && newer) && !held) && !registered
}

/// Two attempts for one exact report and trigger, reset only by a changed basis.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn retry_allowed(same_basis: bool, attempts: u64) -> bool {
    !same_basis || (attempts < 2)
}

/// Definite no-window failures are retried with a bounded delay.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn retry_delay(failures: u64) -> u64 {
    if failures < 2 {
        2
    } else {
        8
    }
}

/// Per-task seat cooldown, independent of no-window resume attempts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeatRetry {
    First,
    Second,
    Third,
    Capped,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn seat_retry(n: u64) -> SeatRetry {
    if n == 1 {
        SeatRetry::First
    } else if n == 2 {
        SeatRetry::Second
    } else if n == 3 {
        SeatRetry::Third
    } else {
        SeatRetry::Capped
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn seat_seconds(x: SeatRetry) -> u64 {
    match x {
        SeatRetry::First => 8,
        SeatRetry::Second => 60,
        SeatRetry::Third => 300,
        SeatRetry::Capped => 900,
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn retry_due(now: u64, deadline: u64) -> bool {
    deadline <= now
}

/// A ready task must also be released by its goal, have a usable route and be free of a take, hold, open predecessor question or automatic installation incident.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn seat_candidate(ready: bool, taken: bool, held: bool, predecessor: bool, routed: bool, incident: bool, goal_allows: bool) -> bool {
    (((((ready && !taken) && !held) && !predecessor) && routed) && !incident) && goal_allows
}

/// Ask only what the journal can decide, granting every remaining condition.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn seat_possible(ready: bool, taken: bool, held: bool) -> bool {
    seat_candidate(ready, taken, held, false, true, false, true)
}

/// What one seat-loop tick may do. `start` opens one interactive session; `idle` starts
/// nothing. Landing priority applies within the repository.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SeatAct {
    Idle,
    Start,
}

/// A start needs an enabled loop, no landing pending, a free slot and takeable work.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn landing_full(count: u64) -> bool {
    2 < count
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn seat_act(enabled: bool, landing_pending: bool, free_slot: bool, has_work: bool) -> SeatAct {
    if ((enabled && !landing_pending) && free_slot) && has_work {
        SeatAct::Start
    } else {
        SeatAct::Idle
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn load_admits(load_per_mille: u64) -> bool {
    load_per_mille <= 2000
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn load_fresh(age_ms: u64, ahead_ms: u64) -> bool {
    (age_ms <= 60000) && (ahead_ms <= 120000)
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn gate_retry_allowed(attempts: u64) -> bool {
    attempts < 1
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn platform_admits(needs_linux: bool, linux: bool, known: bool) -> bool {
    !needs_linux || (known && linux)
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn task_priority(visible: bool) -> u64 {
    if visible {
        2
    } else {
        1
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn priority_before(a: u64, b: u64) -> bool {
    b < a
}

/// What a pass knows of one worker session. `gone`: overlord lists no pane with the recorded id
/// whose process is the recorded shell or, while it runs, the agent that `enter` started; `matching`:
/// that pane's directory is the recorded one; `marked`: the exit mark exists; `registered`: its grant
/// is recorded; `certain`: the pane shows an agent with an exact session id; `exited`: the exit status
/// is written; `taken`, `reported`: the session took its task and reported it; `rested`: the agent
/// ended a turn and waits with no question open; `dirty`: the slot holds uncommitted work;
/// `assigned`: the task's conversation is assigned to this session; `alive`: the pane runs this
/// session's agent (not only its shell).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    pub gone: bool,
    pub matching: bool,
    pub marked: bool,
    pub registered: bool,
    pub certain: bool,
    pub exited: bool,
    pub taken: bool,
    pub reported: bool,
    pub rested: bool,
    pub dirty: bool,
    pub assigned: bool,
    pub alive: bool,
}

/// A restart key follows the same attempt, its live route and the revision created by assignment.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn restart_key(attempt: bool, routed: bool, before: u64, current: u64, same_generation: bool) -> bool {
    (((attempt && routed) && (before < current)) && (current == before.checked_add(1).expect("a number past a u64"))) && same_generation
}

/// Work can only restart through a new claim once it leaves the live phases.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn idle(x: Phase) -> bool {
    match x {
        Phase::Ready => true,
        Phase::Cancelled => true,
        Phase::Accepted => true,
        _ => false,
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn committed_delivery(delivered: bool, committed: bool) -> bool {
    delivered && committed
}

/// In the same generation, a repair can also end by rejection without a revision. A paused task can be cancelled without first returning to ready.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn overtaken(phase: Phase, repair: bool, paused: bool, shipped: bool, before: u64, current: u64, same_generation: bool) -> bool {
    ((same_generation && idle(phase)) && (before <= current)) && (if repair {
        shipped
    } else {
        paused && (match phase {
            Phase::Cancelled => true,
            Phase::Ready => before < current,
            _ => false,
        })
    })
}

/// Compare the journal outcome before applying the revision and generation checks.
/// An absent or unrecognized outcome never authorizes cleanup.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn report_overtaken(phase: Phase, repair: bool, outcome: &str, committed: bool, before: u64, current: u64, same: bool) -> bool {
    overtaken(phase, repair, (*outcome == *(&"waiting".to_owned())) || (*outcome == *(&"uncertain".to_owned())), committed_delivery(*outcome == *(&"delivered".to_owned()), committed), before, current, same)
}

/// `referenced`: a Git ref reaches the slot's HEAD, so releasing the slot cannot strand the
/// checked-out commit after the pane was closed and the grant revoked.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn restart_evidence(exact: bool, ready: bool, keyless: bool, unowned: bool, same_pane: bool, referenced: bool) -> bool {
    ((((exact && ready) && keyless) && unowned) && same_pane) && referenced
}

/// The original registration can outlive its assignment opportunity.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn displaced(f: &Facts, proven: bool) -> bool {
    ((((proven && !f.marked) && !f.dirty) && !f.taken) && !f.assigned) && (f.gone || (f.matching && (f.certain || f.exited)))
}

/// A detected trust prompt is actionable only in the still-running recorded startup pane.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn trust_alert(f: &Facts, child: bool, detected: bool) -> bool {
    ((((!f.registered && !f.exited) && f.matching) && !f.certain) && child) && detected
}

/// Where a session stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Standing {
    Released,
    LeftWork,
    Vanished,
    Foreign,
    Owing,
    Ended,
    Died,
    Seen,
    Unseen,
    Finished,
    Finishing,
    Retiring,
    Quit,
    Stalled,
    Working,
    ExitPending,
}

/// An unmarked reported worker needs a recorded exit even while assigned.
/// A failed pane listing can look empty while the agent still runs.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn stand(f: &Facts) -> Standing {
    if f.gone {
        if f.marked || (if f.reported {
            f.exited
        } else {
            f.assigned && (!f.taken || f.exited)
        }) {
            if f.dirty {
                Standing::LeftWork
            } else {
                Standing::Released
            }
        } else {
            Standing::Vanished
        }
    } else if ((f.assigned && !f.alive) && f.exited) && f.matching {
        if f.marked {
            Standing::Ended
        } else if f.dirty {
            Standing::LeftWork
        } else {
            Standing::Released
        }
    } else if !f.matching {
        Standing::Foreign
    } else if f.marked {
        if f.taken && !f.reported {
            Standing::Owing
        } else {
            Standing::Ended
        }
    } else if !f.registered {
        if f.exited {
            Standing::Died
        } else if f.certain {
            Standing::Seen
        } else {
            Standing::Unseen
        }
    } else if f.reported || (f.rested && !f.taken) {
        if f.exited || f.rested {
            Standing::Finished
        } else {
            Standing::Finishing
        }
    } else if f.exited {
        Standing::Quit
    } else if f.rested {
        Standing::Stalled
    } else {
        Standing::Working
    }
}

/// Within the same inventory, a later claim or a release ends this stamp.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn claim_ended(stamp: u64, current: u64, held: bool) -> bool {
    (stamp < current) || ((stamp == current) && !held)
}

/// The counter and board effects of one refused exit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExitRefusal {
    pub count: u64,
    pub blocked: bool,
}

/// Only consecutive refusals for the same reason carry over.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn exit_refusal(old: &Option<String>, prior: Option<u64>, reason: &str) -> ExitRefusal {
    match ((*old == *(&Some(reason.to_owned()))), prior) {
        (true, Some(n)) => {
            ExitRefusal { count: match bump(n, true) {
                    Some(next) => next,
                    None => limit(),
                }, blocked: 2 <= n }
        }
        (_, _) => ExitRefusal { count: 1, blocked: false },
    }
}

/// Cancellation never authorizes input. Only a recorded exit and a missing
/// pane together can release the recalled peer, subject to the clean tree check.
/// The same exit evidence permits finish after a lost registration reply.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn peer_stand(f: &Facts, retiring: bool) -> Standing {
    if retiring || ((!f.registered && f.gone) && f.exited) {
        if !f.gone {
            Standing::Retiring
        } else if !f.exited {
            Standing::Vanished
        } else if f.dirty {
            Standing::LeftWork
        } else {
            Standing::Released
        }
    } else {
        stand(f)
    }
}

/// Losing an assignment says nothing about a draft in the running CLI.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn restart_standing(gone: bool, exited: bool, rested: bool, pending: bool) -> Standing {
    if exited {
        if gone {
            Standing::Released
        } else {
            Standing::Ended
        }
    } else if pending {
        Standing::ExitPending
    } else if gone {
        Standing::Vanished
    } else if rested {
        Standing::Finished
    } else {
        Standing::Working
    }
}

/// Each exact completion can age into one alert. Resumption or a limit closes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Idle {
    Observed,
    Alert,
    Closed,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn advance(p: u64, f: u64, prev: Idle, next: Idle) -> bool {
    ((p < f) && !(next == Idle::Alert)) || ((p == f) && (((prev == Idle::Observed) && (next == Idle::Alert)) || (!(prev == Idle::Closed) && (next == Idle::Closed))))
}

/// Persist a newer completion before confirming an alert or resumption.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn first_stage(p: u64, f: u64, desired: Idle, confirm_work: bool) -> Idle {
    if (p < f) && ((desired == Idle::Alert) || confirm_work) {
        Idle::Observed
    } else {
        desired
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn idle_time(t: u64, f: u64, n: u64, next: Idle) -> bool {
    ((t <= f) && (f <= n)) && (!(next == Idle::Alert) || (1200000 <= n.saturating_sub(f)))
}

/// Facts about an actual sample. Only the exact registered, assigned provider can advance.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn observable(s: Standing, assigned: bool, same: bool) -> bool {
    (((s == Standing::Stalled) || (s == Standing::Working)) && assigned) && same
}

/// A repeated quota still covers its latest completion. A question cannot raise a new alert.
/// Slot evidence that advanced within 20 minutes withholds the alert without closing it, and closes
/// an alert already sent for this completion.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn observation(s: Standing, active: bool, quota: bool, old: bool, quiet: bool, moved: bool, alerted: bool) -> Idle {
    if (quota || ((s == Standing::Working) && active)) || (alerted && moved) {
        Idle::Closed
    } else if ((s == Standing::Stalled) && old) && quiet {
        Idle::Alert
    } else {
        Idle::Observed
    }
}

/// Where a live member's work stands from the evidence its machine can read in the slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Progress {
    Running,
    Unknown,
    Candidate,
    Recovered,
}

/// Unreadable evidence is unknown; evidence unchanged for 20 minutes makes a stall candidate,
/// the same age the idle alert waits; progress after a candidate stays visible as recovered.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn progress(readable: bool, advanced: u64, now: u64, prev: Progress) -> Progress {
    if !readable {
        Progress::Unknown
    } else if (advanced <= now) && (1200000 <= now.saturating_sub(advanced)) {
        Progress::Candidate
    } else if (prev == Progress::Candidate) || (prev == Progress::Recovered) {
        Progress::Recovered
    } else {
        Progress::Running
    }
}

/// A sample changes the record only when it is newer; a change dates progress at the sample.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn sampled(stored: u64, advanced: u64, time: u64, changed: bool) -> Option<u64> {
    if time <= stored {
        None
    } else {
        Some(if changed {
            time
        } else {
            advanced
        })
    }
}

/// The stall bound stops a turn only when all of its evidence stayed the same for the bound
/// (30 minutes in the installed wake) and none of its own processes is alive besides the agent;
/// silence alone never stops it.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn turn_stop(advanced: u64, now: u64, bound: u64, alive: bool) -> bool {
    (!alive && (advanced <= now)) && (bound <= now.saturating_sub(advanced))
}

/// Only the exact running assignment can attribute a terminal limit to this worker.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn limit_alert(standing: Standing, assigned: bool, same: bool, kind: &str, taken: u64, failure: u64, finished: u64) -> bool {
    (((((standing == Standing::Stalled) && assigned) && same) && ((*kind == *(&"go_limit".to_owned())) || (*kind == *(&"free_limit".to_owned())))) && (taken <= failure)) && (failure <= finished)
}

/// The controller checks the worker, assignment and episode identity together.
/// The existing wait authority must already have been checked.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn limit_notice(current: bool, assigned: bool, registered: bool, matching_key: bool) -> bool {
    ((current && assigned) && registered) && matching_key
}

/// A new resolution starts a distinct episode within a sortie.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn limit_episode(sortie: &str, kind: &str, resolved: u64) -> String {
    [[[[sortie.to_owned(), ":".to_owned()].concat(), kind.to_owned()].concat(), ":".to_owned()].concat(), resolved.to_string()].concat()
}

/// What one pass does; `exit` types the exit text and marks it once typed, and `look` does nothing
/// and fails so that a person looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Act {
    Wait,
    Register,
    Exit,
    Close,
    Release,
    Look,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn standing_act(x: Standing) -> Act {
    match x {
        Standing::Released => Act::Release,
        Standing::Ended => Act::Close,
        Standing::Seen => Act::Register,
        Standing::Finished => Act::Exit,
        Standing::Unseen => Act::Wait,
        Standing::Finishing => Act::Wait,
        Standing::Retiring => Act::Wait,
        Standing::Working => Act::Wait,
        _ => Act::Look,
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn standing_says(x: Standing) -> String {
    match x {
        Standing::Released => "Ended: the pane is gone and the slot is released".to_owned(),
        Standing::LeftWork => "Look: the session ended and its slot holds uncommitted work".to_owned(),
        Standing::Vanished => "Look: the pane is gone and no exit was typed".to_owned(),
        Standing::Foreign => "Look: the pane is no longer in the recorded directory".to_owned(),
        Standing::Owing => "Look: the exit was typed while taken work is unreported".to_owned(),
        Standing::Ended => "Ended: closing the pane".to_owned(),
        Standing::Died => "Look: the agent exited before it was registered".to_owned(),
        Standing::Seen => "Registering the session overlord reports".to_owned(),
        Standing::Unseen => "Waiting: overlord reports no exact session id yet; a dialog in the pane looks the same".to_owned(),
        Standing::Finished => "Typing the exit text: the work is reported or nothing was taken".to_owned(),
        Standing::Retiring => "Waiting: the peer keeps its slot until its agent exits".to_owned(),
        Standing::Finishing => "Waiting: the work is reported and the agent is still in its turn".to_owned(),
        Standing::ExitPending => "Look: exit reserved, child exit unconfirmed. Check the worker before acting.".to_owned(),
        Standing::Quit => "Look: the agent exited without a report".to_owned(),
        Standing::Stalled => "Look: CLI state is idle and taken work has no report".to_owned(),
        Standing::Working => "Waiting: the agent is working".to_owned(),
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for SeatRetry {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "First" => Self::First,
            "Second" => Self::Second,
            "Third" => Self::Third,
            "Capped" => Self::Capped,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::First => serde_json::json!(["First"]),
            Self::Second => serde_json::json!(["Second"]),
            Self::Third => serde_json::json!(["Third"]),
            Self::Capped => serde_json::json!(["Capped"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for SeatAct {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Idle" => Self::Idle,
            "Start" => Self::Start,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Idle => serde_json::json!(["Idle"]),
            Self::Start => serde_json::json!(["Start"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Facts {
    fn read(value: &serde_json::Value) -> Self {
        Self { gone: crate::test_lean::Case::read(&value[0]), matching: crate::test_lean::Case::read(&value[1]), marked: crate::test_lean::Case::read(&value[2]), registered: crate::test_lean::Case::read(&value[3]), certain: crate::test_lean::Case::read(&value[4]), exited: crate::test_lean::Case::read(&value[5]), taken: crate::test_lean::Case::read(&value[6]), reported: crate::test_lean::Case::read(&value[7]), rested: crate::test_lean::Case::read(&value[8]), dirty: crate::test_lean::Case::read(&value[9]), assigned: crate::test_lean::Case::read(&value[10]), alive: crate::test_lean::Case::read(&value[11]) }
    }
    fn show(&self) -> serde_json::Value {
        serde_json::json!([crate::test_lean::Case::show(&self.gone), crate::test_lean::Case::show(&self.matching), crate::test_lean::Case::show(&self.marked), crate::test_lean::Case::show(&self.registered), crate::test_lean::Case::show(&self.certain), crate::test_lean::Case::show(&self.exited), crate::test_lean::Case::show(&self.taken), crate::test_lean::Case::show(&self.reported), crate::test_lean::Case::show(&self.rested), crate::test_lean::Case::show(&self.dirty), crate::test_lean::Case::show(&self.assigned), crate::test_lean::Case::show(&self.alive)])
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Standing {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Released" => Self::Released,
            "LeftWork" => Self::LeftWork,
            "Vanished" => Self::Vanished,
            "Foreign" => Self::Foreign,
            "Owing" => Self::Owing,
            "Ended" => Self::Ended,
            "Died" => Self::Died,
            "Seen" => Self::Seen,
            "Unseen" => Self::Unseen,
            "Finished" => Self::Finished,
            "Finishing" => Self::Finishing,
            "Retiring" => Self::Retiring,
            "Quit" => Self::Quit,
            "Stalled" => Self::Stalled,
            "Working" => Self::Working,
            "ExitPending" => Self::ExitPending,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Released => serde_json::json!(["Released"]),
            Self::LeftWork => serde_json::json!(["LeftWork"]),
            Self::Vanished => serde_json::json!(["Vanished"]),
            Self::Foreign => serde_json::json!(["Foreign"]),
            Self::Owing => serde_json::json!(["Owing"]),
            Self::Ended => serde_json::json!(["Ended"]),
            Self::Died => serde_json::json!(["Died"]),
            Self::Seen => serde_json::json!(["Seen"]),
            Self::Unseen => serde_json::json!(["Unseen"]),
            Self::Finished => serde_json::json!(["Finished"]),
            Self::Finishing => serde_json::json!(["Finishing"]),
            Self::Retiring => serde_json::json!(["Retiring"]),
            Self::Quit => serde_json::json!(["Quit"]),
            Self::Stalled => serde_json::json!(["Stalled"]),
            Self::Working => serde_json::json!(["Working"]),
            Self::ExitPending => serde_json::json!(["ExitPending"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for ExitRefusal {
    fn read(value: &serde_json::Value) -> Self {
        Self { count: crate::test_lean::Case::read(&value[0]), blocked: crate::test_lean::Case::read(&value[1]) }
    }
    fn show(&self) -> serde_json::Value {
        serde_json::json!([crate::test_lean::Case::show(&self.count), crate::test_lean::Case::show(&self.blocked)])
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Idle {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Observed" => Self::Observed,
            "Alert" => Self::Alert,
            "Closed" => Self::Closed,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Observed => serde_json::json!(["Observed"]),
            Self::Alert => serde_json::json!(["Alert"]),
            Self::Closed => serde_json::json!(["Closed"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Progress {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Running" => Self::Running,
            "Unknown" => Self::Unknown,
            "Candidate" => Self::Candidate,
            "Recovered" => Self::Recovered,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Running => serde_json::json!(["Running"]),
            Self::Unknown => serde_json::json!(["Unknown"]),
            Self::Candidate => serde_json::json!(["Candidate"]),
            Self::Recovered => serde_json::json!(["Recovered"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Act {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Wait" => Self::Wait,
            "Register" => Self::Register,
            "Exit" => Self::Exit,
            "Close" => Self::Close,
            "Release" => Self::Release,
            "Look" => Self::Look,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Wait => serde_json::json!(["Wait"]),
            Self::Register => serde_json::json!(["Register"]),
            Self::Exit => serde_json::json!(["Exit"]),
            Self::Close => serde_json::json!(["Close"]),
            Self::Release => serde_json::json!(["Release"]),
            Self::Look => serde_json::json!(["Look"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
pub fn rule(name: &str, args: &[serde_json::Value]) -> Option<serde_json::Value> {
    use crate::test_lean::Case;
    Some(match name {
        "cron_quiet" => cron_quiet(Case::read(&args[0]), Case::read(&args[1])).show(),
        "cron_covers" => cron_covers(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4]), Case::read(&args[5])).show(),
        "cron_judge" => cron_judge(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "cron_hold" => cron_hold(Case::read(&args[0]), Case::read(&args[1])).show(),
        "cron_admit" => cron_admit(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "cron_release" => cron_release(Case::read(&args[0]), Case::read(&args[1])).show(),
        "cron_return" => cron_return(Case::read(&args[0]), Case::read(&args[1])).show(),
        "cron_resume" => cron_resume(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "trust_add" => trust_add(Case::read(&args[0]), Case::read(&args[1])).show(),
        "trust_remove" => trust_remove(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "resume" => resume(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "retry_allowed" => retry_allowed(Case::read(&args[0]), Case::read(&args[1])).show(),
        "retry_delay" => retry_delay(Case::read(&args[0])).show(),
        "seat_retry" => seat_retry(Case::read(&args[0])).show(),
        "seat_seconds" => seat_seconds(Case::read(&args[0])).show(),
        "retry_due" => retry_due(Case::read(&args[0]), Case::read(&args[1])).show(),
        "seat_candidate" => seat_candidate(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4]), Case::read(&args[5]), Case::read(&args[6])).show(),
        "seat_possible" => seat_possible(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "landing_full" => landing_full(Case::read(&args[0])).show(),
        "seat_act" => seat_act(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "load_admits" => load_admits(Case::read(&args[0])).show(),
        "load_fresh" => load_fresh(Case::read(&args[0]), Case::read(&args[1])).show(),
        "gate_retry_allowed" => gate_retry_allowed(Case::read(&args[0])).show(),
        "platform_admits" => platform_admits(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "task_priority" => task_priority(Case::read(&args[0])).show(),
        "priority_before" => priority_before(Case::read(&args[0]), Case::read(&args[1])).show(),
        "restart_key" => restart_key(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4])).show(),
        "idle" => idle(Case::read(&args[0])).show(),
        "committed_delivery" => committed_delivery(Case::read(&args[0]), Case::read(&args[1])).show(),
        "overtaken" => overtaken(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4]), Case::read(&args[5]), Case::read(&args[6])).show(),
        "report_overtaken" => report_overtaken(Case::read(&args[0]), Case::read(&args[1]), &<String>::read(&args[2]), Case::read(&args[3]), Case::read(&args[4]), Case::read(&args[5]), Case::read(&args[6])).show(),
        "restart_evidence" => restart_evidence(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4]), Case::read(&args[5])).show(),
        "displaced" => displaced(&<Facts>::read(&args[0]), Case::read(&args[1])).show(),
        "trust_alert" => trust_alert(&<Facts>::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "stand" => stand(&<Facts>::read(&args[0])).show(),
        "claim_ended" => claim_ended(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "exit_refusal" => exit_refusal(&<Option<String>>::read(&args[0]), Case::read(&args[1]), &<String>::read(&args[2])).show(),
        "peer_stand" => peer_stand(&<Facts>::read(&args[0]), Case::read(&args[1])).show(),
        "restart_standing" => restart_standing(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "advance" => advance(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "first_stage" => first_stage(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "idle_time" => idle_time(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "observable" => observable(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "observation" => observation(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4]), Case::read(&args[5]), Case::read(&args[6])).show(),
        "progress" => progress(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "sampled" => sampled(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "turn_stop" => turn_stop(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "limit_alert" => limit_alert(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), &<String>::read(&args[3]), Case::read(&args[4]), Case::read(&args[5]), Case::read(&args[6])).show(),
        "limit_notice" => limit_notice(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "limit_episode" => limit_episode(&<String>::read(&args[0]), &<String>::read(&args[1]), Case::read(&args[2])).show(),
        "standing_act" => standing_act(Case::read(&args[0])).show(),
        "standing_says" => standing_says(Case::read(&args[0])).show(),
        _ => return None,
    })
}
