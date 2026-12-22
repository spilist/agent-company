// Generated from journal/spec/Board.lean.
use crate::journal::generated::Phase;
use crate::journal::types::GoalOutcome;
use crate::workspace::types::{Attention, Level};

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
pub fn phases() -> Vec<Phase> {
    vec![Phase::Ready, Phase::Running, Phase::Waiting, Phase::Reported, Phase::Accepted, Phase::Cancelled]
}

/// Terminal phases used by the CLI summary and by its filters on later snapshots.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn finished_phases() -> Vec<Phase> {
    (&phases()).iter().filter(|&&a| finished(a)).cloned().collect::<Vec<_>>()
}

/// A configured decision route needs an endpoint and explicit consent.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn decision_enabled(routed: bool, endpoint: bool, consent: bool) -> bool {
    (routed && endpoint) && consent
}

/// Recheck the device even for legacy events already in the outbox.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn decision_push(enabled: bool, decision: bool, newer: bool) -> bool {
    (enabled && decision) && newer
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn work_finished(work: &[Phase]) -> bool {
    work.iter().all(|&a| finished(a))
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

/// A daily post consumes its KST day. Other intervals retain an elapsed minimum.
/// Separate this from the clock check so both sample products fit the translation bound.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn retro_interval(last_end: u64, now: u64, midnight: u64, period_secs: u64) -> bool {
    if period_secs == 86400 {
        last_end < midnight
    } else {
        (period_secs <= now) && (last_end <= now.saturating_sub(period_secs))
    }
}

/// The configured time is a floor even when an interval has elapsed.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn retro_due(last_end: u64, install: u64, now: u64, scheduled: u64, elapsed: bool) -> bool {
    (scheduled <= now) && (if last_end == 0 {
        (0 < install) && (install < scheduled)
    } else {
        elapsed
    })
}

/// What the retro conversation recorded, after the acceptance, about whether the problem the work
/// addressed came back: nothing yet, an improvement, a recurrence, no chance to compare yet, or an
/// explicit stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    Unobserved,
    Improved,
    Recurred,
    NotYet,
    Stopped,
}

/// Whether the problem occurred less, from how often it occurred and how many chances it had, before
/// and after the change. Both sides need three chances, and the later count must be at least three below
/// and at most half of what the earlier rate predicts for the later chances, so neither a spell too short
/// to tell nor ordinary variation in a large count passes.
/// The translation has no products, so the caller compares both counts over the same chances:
/// `later` is `after * beforeChances` and `predicted` is `before * afterChances`.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn fewer(before_chances: u64, after_chances: u64, later: u64, predicted: u64) -> bool {
    ((((3 <= before_chances) && (3 <= after_chances)) && (later <= predicted)) && (later <= predicted.saturating_sub(later))) && (before_chances <= predicted.saturating_sub(later).saturating_sub(before_chances).saturating_sub(before_chances))
}

/// How a claim reads. An improvement needs counts showing fewer occurrences (`counted`), else its
/// effect stays unobserved, and a retro after the first one that listed the acceptance, posted before
/// the claim (`compared`), else it reads as no chance yet.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn effect_seen(claimed: Effect, compared: bool, counted: bool) -> Effect {
    match claimed {
        Effect::Improved => {
            if counted {
                if compared {
                    Effect::Improved
                } else {
                    Effect::NotYet
                }
            } else {
                Effect::Unobserved
            }
        }
        other => other,
    }
}

/// Whether the effect still needs a comparison; an acceptance of the measure is not one.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn effect_open(x: Effect) -> bool {
    match x {
        Effect::Unobserved => true,
        Effect::Recurred => true,
        Effect::NotYet => true,
        Effect::Improved => false,
        Effect::Stopped => false,
    }
}

/// Follow directly linked work until it ends, and after an acceptance until its effect is
/// observed as improved or stopped; a fresh acceptance is always shown once.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn retro_action(phase: Phase, fresh_acceptance: bool, effect: Effect) -> bool {
    !finished(phase) || ((phase == Phase::Accepted) && (fresh_acceptance || effect_open(effect)))
}

/// Whether a journal entry was recorded before the interpretation; times are milliseconds and
/// `none` is a time that could not be read.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn earlier(frame: u64, x: Option<u64>) -> bool {
    match x {
        Some(entry) => entry < frame,
        None => false,
    }
}

/// An interpretation stands while the conversation's basis is the one it read and every journal
/// entry about the work it concerns was recorded before it.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn frame_current(basis: bool, frame: Option<u64>, entries: &[Option<u64>]) -> bool {
    basis && (match frame {
        Some(entry) => entries.iter().all(|&a| earlier(entry, a)),
        None => false,
    })
}

/// A journal task and the mission it belongs to, by id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Work {
    pub task: String,
    pub mission: String,
}

/// What an interpretation names: its conversation's target, its links, and what that conversation
/// was interpreted into. `interpretations` pairs a conversation with the mission or task made from it.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn named(thread: &str, target: &Option<String>, links: &[String], interpretations: &[(String, String)]) -> Vec<String> {
    [[target.to_owned().into_iter().collect::<Vec<_>>(), links.to_owned()].concat(), (&interpretations.iter().filter(|&x_1| (*(&x_1.0) == *thread)).cloned().collect::<Vec<_>>()).iter().map(|x| x.1.to_owned()).collect::<Vec<_>>()].concat()
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn touches(names: &[String], work: &Work) -> bool {
    names.iter().any(|candidate| *candidate == *(&work.task)) || names.iter().any(|candidate_1| *candidate_1 == *(&work.mission))
}

/// What an interpretation concerns: what it names, each named task's mission, and each named
/// mission's tasks. Missions and tasks are told apart by the journal, not by how they were named:
/// their ids are request keys, which the journal keeps distinct.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn concerned(names: &[String], journal: &[Work]) -> Vec<String> {
    [names.to_owned(), (&journal.iter().filter(|&work_1| touches(names, work_1)).cloned().collect::<Vec<_>>()).iter().flat_map(|work| vec![work.task.to_owned(), work.mission.to_owned()]).collect::<Vec<_>>()].concat()
}

/// How a question reads to the one looking at it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Asking {
    Answered,
    Withdrawn,
    Superseded,
    Stale,
    Waiting,
    Yours,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn asking(answered: bool, withdrawn: bool, superseded: bool, current: bool, mine: bool) -> Asking {
    if answered {
        Asking::Answered
    } else if withdrawn {
        Asking::Withdrawn
    } else if superseded {
        Asking::Superseded
    } else if !current {
        Asking::Stale
    } else if !mine {
        Asking::Waiting
    } else {
        Asking::Yours
    }
}

/// A question the viewer must decide: open, current and asked of the viewer, in a conversation
/// whose work, if it has any, was not cancelled.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn decides(state: Asking, work: Option<Phase>) -> bool {
    (state == Asking::Yours) && !(work == Some(Phase::Cancelled))
}

/// The goal a question belongs to: the mission its conversation is about, or the mission of the
/// task it is about.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn goal_of(target: &Option<String>, missions: &[String], journal: &[Work]) -> Option<String> {
    match target {
        Some(id) => {
            if !(&missions.iter().filter(|&x| (*x == *id)).cloned().collect::<Vec<_>>()).is_empty() {
                Some(id.to_owned())
            } else {
                journal.iter().find_map(|work| (if *(&work.task) == *id {
                    Some(work.mission.to_owned())
                } else {
                    None
                }))
            }
        }
        None => None,
    }
}

/// The board a conversation is drawn on: its goal's, or `none` for the board of everything else
/// (main, sessions and documents).
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn board_of(goal: &Option<String>) -> Option<String> {
    goal.to_owned()
}

/// The area a goal belongs to, from the areas that goals name; a goal that names none, and
/// every conversation outside a goal, has no area, and nothing guesses one.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn area_of(goal: &Option<String>, claims: &[(String, String)]) -> Option<String> {
    match goal {
        Some(id) => {
            claims.iter().find_map(|pair| (if *(&pair.0) == *id {
                Some(pair.1.to_owned())
            } else {
                None
            }))
        }
        None => None,
    }
}

/// How one completion condition is drawn: from its task's phase and whether a question leaves it
/// undecided. Lines inside one task share its mark, as the task is the unit that is judged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Square {
    Met,
    Unmet,
    Undecided,
    Dropped,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn condition_square(phase: Phase, undecided: bool) -> Square {
    if undecided {
        Square::Undecided
    } else {
        match phase {
            Phase::Accepted => Square::Met,
            Phase::Cancelled => Square::Dropped,
            _ => Square::Unmet,
        }
    }
}

/// A question nobody has settled: still awaiting a response or a new proposal.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn unsettled(x: Asking) -> bool {
    match x {
        Asking::Answered => false,
        Asking::Withdrawn => false,
        Asking::Superseded => false,
        _ => true,
    }
}

/// An explicit link can cross retro periods. Older stores also have unlinked questions.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn successor(answered: bool, withdrawn: bool, linked: &Option<String>, later: &Option<String>) -> Option<String> {
    if withdrawn {
        None
    } else if linked.is_some() {
        linked.to_owned()
    } else if answered {
        None
    } else {
        later.to_owned()
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn can_withdraw(same_thread: bool, state: Asking) -> bool {
    same_thread && unsettled(state)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Replacement {
    Refuse,
    Reuse,
    Replace,
    Fresh,
}

/// A correction can still cite the last answered question when no other ask intervened.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn replacement(explicit: bool, matches_last: bool, same_content: bool, state: Asking) -> Replacement {
    if explicit {
        if matches_last && (unsettled(state) || (state == Asking::Answered)) {
            Replacement::Replace
        } else {
            Replacement::Refuse
        }
    } else if !unsettled(state) {
        Replacement::Fresh
    } else if same_content && ((state == Asking::Waiting) || (state == Asking::Yours)) {
        Replacement::Reuse
    } else {
        Replacement::Replace
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn review_answers(main: bool, commander: bool, state: Asking, work: Option<Phase>) -> bool {
    ((main && commander) && (state == Asking::Waiting)) && !(work == Some(Phase::Cancelled))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn possible_answer(commander: bool, comment: bool, same_thread: bool, later: bool) -> bool {
    ((commander && comment) && same_thread) && later
}

/// Whether a question leaves work undecided: it is unsettled, and it was asked in a conversation
/// about that work or names the work among what it affects. The work's phase plays no part, so a
/// question on accepted work still shows.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn undecided(task: &str, target: &Option<String>, affects: &[String], state: Asking) -> bool {
    unsettled(state) && (&[target.to_owned().into_iter().collect::<Vec<_>>(), affects.to_owned()].concat()).iter().any(|candidate| *candidate == *task)
}

/// How much of a goal's work its consumer accepted, and how much was cancelled.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn met(work: &[Phase]) -> u64 {
    work.iter().filter(|&&x| (x == Phase::Accepted)).cloned().collect::<Vec<_>>().len() as u64
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn dropped(work: &[Phase]) -> u64 {
    work.iter().filter(|&&x| (x == Phase::Cancelled)).cloned().collect::<Vec<_>>().len() as u64
}

/// A goal nobody has begun or questioned, which the board keeps to one line.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn untouched(asked: bool, work: &[Phase]) -> bool {
    !asked && work.iter().all(|&x| (x == Phase::Ready))
}

/// A goal leaves the goal overview only when it is closed and none of its work is undecided: a
/// question settles apart from the phase, so a closed goal with undecided work still awaits a decision.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn settled(closed: bool, asked: bool) -> bool {
    closed && !asked
}

/// The person who can move work on the first screen. A pending decision
/// already has a row of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitRole {
    Judge,
    Session,
    OmitRow,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn wait_role(closed: bool, decided: bool, phase: Phase) -> WaitRole {
    if closed || decided {
        WaitRole::OmitRow
    } else {
        match phase {
            Phase::Reported => WaitRole::Judge,
            Phase::Waiting => WaitRole::Session,
            _ => WaitRole::OmitRow,
        }
    }
}

/// An automatic report keeps its judge. Until installation is recorded,
/// its next check is about the queue. An open question takes precedence.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn queue_step(asked: bool, eligible: bool, done: bool, publishing: bool, ready: bool, compared: bool, different: bool) -> Option<String> {
    if (asked || !eligible) || done {
        None
    } else if publishing {
        Some("Check publication".to_owned())
    } else if ready {
        Some("Check final verification".to_owned())
    } else if !compared {
        Some("Check queue status".to_owned())
    } else if different {
        Some("Recheck base · differs from installed version".to_owned())
    } else {
        Some("Check review and installation decision".to_owned())
    }
}

/// Whose turn an unfinished task of a goal is on the home's goal pulse. It extends `waitRole`: the
/// judge once the task is reported, its worker while it waits on a condition or runs, and nobody's
/// yet while it waits for pickup. A question about the task is drawn only by its own decision card and
/// the red square, never as a turn, so the pulse does not draw it twice. A closed goal has no turns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Turn {
    Judge,
    Worker,
    Pickup,
    None,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn pulse_turn(closed: bool, decided: bool, phase: Phase) -> Turn {
    match wait_role(closed, decided, phase) {
        WaitRole::Judge => Turn::Judge,
        WaitRole::Session => Turn::Worker,
        WaitRole::OmitRow => {
            if closed || decided {
                Turn::None
            } else {
                match phase {
                    Phase::Running => Turn::Worker,
                    Phase::Ready => Turn::Pickup,
                    _ => Turn::None,
                }
            }
        }
    }
}

/// What happens next on a turn: the judge assesses the report, a waiting worker resumes on the
/// condition its report names, a running worker works, and someone takes work no one has taken; no
/// one is pending.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Next {
    Hold,
    Queue,
    Assess,
    Resume,
    Work,
    Take,
    None,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn turn_next(held: bool, queued: bool, x: Turn, x_1: Phase) -> Next {
    match (x, x_1) {
        (Turn::Judge, _) => {
            if held {
                Next::Hold
            } else if queued {
                Next::Queue
            } else {
                Next::Assess
            }
        }
        (Turn::Worker, Phase::Waiting) => Next::Resume,
        (Turn::Worker, _) => Next::Work,
        (Turn::Pickup, _) => {
            if held {
                Next::Hold
            } else {
                Next::Take
            }
        }
        (Turn::None, _) => Next::None,
    }
}

/// The record that dates when a turn began: the latest report for a judge or a wait, the take of
/// the current sortie for running work, and for work waiting for pickup the later of its latest
/// revision and its latest rejection (`reopenedAt`), since a rejection returns work to pickup
/// without a revision. Nothing else dates a turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Since {
    Report,
    Sortie,
    Reopened,
    None,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn turn_since(x: Turn, x_1: Phase) -> Since {
    match (x, x_1) {
        (Turn::Judge, _) => Since::Report,
        (Turn::Worker, Phase::Waiting) => Since::Report,
        (Turn::Worker, _) => Since::Sortie,
        (Turn::Pickup, _) => Since::Reopened,
        (Turn::None, _) => Since::None,
    }
}

/// When work went back to pickup, in milliseconds: the later of its latest revision and its latest
/// rejection; unknown only when neither is recorded.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn reopened_at(x: Option<u64>, x_1: Option<u64>) -> Option<u64> {
    match (x, x_1) {
        (Some(revised), Some(rejected)) => Some(revised.max(rejected)),
        (Some(revised_1), None) => Some(revised_1),
        (None, rejected_1) => rejected_1,
    }
}

/// The order of a goal's turns: dated before undated, older first.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn pulse_before(x: Option<u64>, x_1: Option<u64>) -> bool {
    match (x, x_1) {
        (Some(revised), Some(rejected)) => revised < rejected,
        (Some(_), None) => true,
        (None, _) => false,
    }
}

/// Who holds a turn: the judge, the session of the task's own conversation for its worker (as on
/// the waiting list), and the routed session for manual pickup.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn turn_who(manual: bool, turn: Turn, judge: &str, session: &Option<String>) -> Option<String> {
    match turn {
        Turn::Judge => Some(judge.to_owned()),
        Turn::Worker => session.to_owned(),
        Turn::Pickup => {
            if manual {
                session.to_owned()
            } else {
                None
            }
        }
        Turn::None => None,
    }
}

/// A session that held the main commission and is no longer among the live main sessions: work
/// whose turn it holds waits on a former lead.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn former_main(held: bool, live: bool) -> bool {
    held && !live
}

/// The order of a goal's acceptances, in milliseconds: dated before undated (`acceptedRank`), newer
/// first. Only complete dates establish recency.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn accepted_before(x: Option<u64>, x_1: Option<u64>) -> bool {
    match (x, x_1) {
        (Some(revised), Some(rejected)) => rejected < revised,
        (Some(_), None) => true,
        (None, _) => false,
    }
}

/// An undated acceptance could be newer than the first dated one.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn latest_known(dated: u64, accepted: u64) -> bool {
    dated == accepted
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn pulse_shown() -> u64 {
    4
}

/// Which assessment dates a task's acceptance on a product: one that accepts the report the task
/// stands on, while the task is accepted. An older acceptance of reopened work, a rejection or an
/// acceptance left on cancelled work dates nothing, and nothing else is given a date.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn dates_acceptance(accepted: bool, accepts: bool, current: bool) -> bool {
    (accepted && accepts) && current
}

/// Who one stretch of a task's wait is on, read from records alone: an open question names
/// its respondent, the commander first; once an answer arrived or the task was made ready again, the
/// next start belongs to main or to automatic resume; with no such record nobody is named.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitHolder {
    Commander,
    Main,
    Released,
    Unattributed,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn wait_holder(commander_asked: bool, main_asked: bool, released: bool) -> WaitHolder {
    if commander_asked {
        WaitHolder::Commander
    } else if main_asked {
        WaitHolder::Main
    } else if released {
        WaitHolder::Released
    } else {
        WaitHolder::Unattributed
    }
}

/// What a receipt's phase does to a wait in progress: it keeps waiting, releases the wait for
/// the next start, continues the work (a worker started or reported), or ends the task.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitEnd {
    Waiting,
    Released,
    Resumed,
    Ended,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn wait_end(x: Phase) -> WaitEnd {
    match x {
        Phase::Waiting => WaitEnd::Waiting,
        Phase::Ready => WaitEnd::Released,
        Phase::Running => WaitEnd::Resumed,
        Phase::Reported => WaitEnd::Resumed,
        Phase::Accepted => WaitEnd::Ended,
        Phase::Cancelled => WaitEnd::Ended,
    }
}

/// What a conversation shows as its standing on the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    YourDecision,
    YourAssessment,
    QuestionStale,
    NewInput,
    KnowledgeStale,
    NeedsOwner,
    YourAttention,
    CommanderAttention,
    MainToResolve,
    Work(Phase),
    Awaiting,
    Conversation,
}

/// The facts a conversation's standing is read from, for the one looking at it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thread {
    /// One of the conversation's questions `decides` for the viewer; Rust reads it from the same
    /// questions it lists as decisions.
    pub asked: bool,
    /// The viewer owns the next assessment according to the goal's turn.
    pub assessing: bool,
    /// An open question's subject changed after it was asked, so it must be asked again.
    pub outdated: bool,
    pub framed: bool,
    /// The latest interpretation is still current.
    pub current: bool,
    pub raised: Attention,
    pub published: bool,
    /// The adopted knowledge still matches its file and basis.
    pub verified: bool,
    pub phase: Option<Phase>,
    pub owned: bool,
    /// The viewer is the commander.
    pub commander: bool,
    /// Unread input awaits the conversation's receiver.
    pub pending: bool,
}

/// Whether a completed conversation owes its conclusion wiki: completed, not published and not dismissed.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn wiki_outstanding(completed: bool, published: bool, dismissed: bool) -> bool {
    (completed && !published) && !dismissed
}

/// Whether a new proposal is needed: outstanding without a current proposal; this only hides the action.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn needs_new_proposal(outstanding: bool, proposed: bool) -> bool {
    outstanding && !proposed
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn assessing(consumer: bool, question_open: bool, held: bool, queued: bool, phase: Phase) -> bool {
    consumer && (turn_next(held, queued, pulse_turn(false, question_open, phase), phase) == Next::Assess)
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn status(t: &Thread) -> Status {
    if t.asked {
        Status::YourDecision
    } else if t.outdated {
        Status::QuestionStale
    } else if t.assessing {
        Status::YourAssessment
    } else if t.framed && !t.current {
        Status::NewInput
    } else if t.published && !t.verified {
        Status::KnowledgeStale
    } else {
        match t.phase.filter(|&a| finished(a)) {
            Some(phase) => Status::Work(phase),
            None => {
                if !t.owned {
                    Status::NeedsOwner
                } else if t.framed && (t.raised == Attention::Commander) {
                    if t.commander {
                        Status::YourAttention
                    } else {
                        Status::CommanderAttention
                    }
                } else if t.framed && (t.raised == Attention::Main) {
                    Status::MainToResolve
                } else {
                    match t.phase {
                        Some(phase_1) => Status::Work(phase_1),
                        None => {
                            if t.pending {
                                Status::Awaiting
                            } else {
                                Status::Conversation
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Whether the conversation is counted among those that need the viewer.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn needs_me(t: &Thread) -> bool {
    ((t.asked || t.outdated) || ((t.commander && t.framed) && (t.raised == Attention::Commander))) || t.assessing
}

/// What needs the viewer without a question: a stale question that must be asked again,
/// an assessment that is theirs to give, or an interpretation that asks the commander to look.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn also_needs_me(t: &Thread) -> bool {
    !t.asked && needs_me(t)
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn phase_label(x: Phase) -> String {
    match x {
        Phase::Ready => "Ready for pickup".to_owned(),
        Phase::Running => "In progress".to_owned(),
        Phase::Waiting => "Waiting on a condition".to_owned(),
        Phase::Reported => "Needs consumer assessment".to_owned(),
        Phase::Accepted => "Complete".to_owned(),
        Phase::Cancelled => "Cancelled".to_owned(),
    }
}

/// The words an owed wiki is listed with.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn wiki_owed_label(owner: &str, proposed: bool) -> String {
    [["Wiki owed · owner: ".to_owned(), owner.to_owned()].concat(), (if proposed {
        " · proposal exists".to_owned()
    } else {
        " · proposal needed".to_owned()
    })].concat()
}

/// The words a goal's work is listed with. A question the viewer must answer replaces them, and
/// another unsettled question comes before them; reported work awaits its judge. Ready work stays
/// ready in the journal, but a new start refuses it while an earlier start still holds it in the slot
/// or peer ledgers (`resume::already_held`), or when those ledgers were not read, so it is not
/// offered for pickup.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn work_label(yours: bool, asked: bool, held: bool, unread: bool, phase: Phase) -> String {
    if yours {
        "Your decision".to_owned()
    } else {
        [(if asked {
            "Undecided · ".to_owned()
        } else {
            "".to_owned()
        }), (if phase == Phase::Reported {
            "Awaiting judgement".to_owned()
        } else if (phase == Phase::Ready) && unread {
            "Start holdings unread".to_owned()
        } else if (phase == Phase::Ready) && held {
            "Held by an earlier start".to_owned()
        } else {
            phase_label(phase)
        })].concat()
    }
}

/// The name a standing is reported under.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn status_name(x: Status) -> String {
    match x {
        Status::YourDecision => "your_decision".to_owned(),
        Status::YourAssessment => "your_assessment".to_owned(),
        Status::QuestionStale => "question_stale".to_owned(),
        Status::NewInput => "new_input".to_owned(),
        Status::KnowledgeStale => "knowledge_stale".to_owned(),
        Status::NeedsOwner => "needs_owner".to_owned(),
        Status::YourAttention => "your_attention".to_owned(),
        Status::CommanderAttention => "commander_attention".to_owned(),
        Status::MainToResolve => "main_to_resolve".to_owned(),
        Status::Work(_) => "work".to_owned(),
        Status::Awaiting => "awaiting".to_owned(),
        Status::Conversation => "conversation".to_owned(),
    }
}

/// The words a standing is shown with; work the commander has spoken on is marked as work so its
/// phase is not read as an answer to the message.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn status_label(spoken: bool, x: Status) -> String {
    match x {
        Status::YourDecision => "Your decision".to_owned(),
        Status::YourAssessment => "Your assessment".to_owned(),
        Status::QuestionStale => "Question must be asked again".to_owned(),
        Status::NewInput => "New input to consider".to_owned(),
        Status::KnowledgeStale => "Knowledge needs review".to_owned(),
        Status::NeedsOwner => "Needs an owner".to_owned(),
        Status::YourAttention => "Your attention".to_owned(),
        Status::CommanderAttention => "Commander attention".to_owned(),
        Status::MainToResolve => "Main to resolve".to_owned(),
        Status::Awaiting => "Awaiting a response".to_owned(),
        Status::Conversation => "Conversation".to_owned(),
        Status::Work(phase) => {
            [(if spoken {
                "Work · ".to_owned()
            } else {
                "".to_owned()
            }), phase_label(phase)].concat()
        }
    }
}

/// How a message stands against what has been adopted and interpreted so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mark {
    Uncovered,
    Recent,
    Covered,
}

/// `adopted` and `interpreted` count the messages the adopted knowledge and the latest
/// interpretation read; `index` is the message's place in its conversation from zero.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn mark(adopted: Option<u64>, interpreted: Option<u64>, index: u64) -> Mark {
    if adopted.is_some_and(|x_1| (x_1 <= index)) {
        Mark::Uncovered
    } else if interpreted.is_some_and(|x| (x <= index)) {
        Mark::Recent
    } else {
        Mark::Covered
    }
}

/// The order standing conditions are listed in; lower comes first.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn urgency(x: Level) -> u64 {
    match x {
        Level::Attention => 0,
        Level::Unknown => 1,
        Level::Ok => 2,
    }
}

/// Whether a comment may name a report: only when it names one, that report exists, and it
/// belongs to the same work the comment's conversation is about. An unbound comment is allowed.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn report_bound(has_report: bool, found: bool, same_work: bool) -> bool {
    !has_report || (found && same_work)
}

/// The review status one line on a report card shows for that report's own commit, computed by
/// the server from the reviews on the proposals of the task's conversations. A commitless report is
/// unknown. Any unresolved finding on any of those reviews, whatever head or plan it was delivered
/// on, is blocked, whatever else passed; so is a delivered block without findings at the report's
/// commit, which only a stored record from before such blocks were refused can be. Coverage counts only
/// reviews recorded with the report's exact commit, per proposal: fewer credited reviews than that
/// proposal's critique selection, or a selection of zero, is unknown, never a pass; the server reads
/// the card as covered when some proposal of the task meets its own selection, and shows the receipt
/// of that proposal's first credited review. A block delivered at the report's commit is shown as
/// overruled once all its findings are settled, by a fix without a new head or by a rejection, so a
/// disposition never turns a reviewer's block into a pass. The web client draws the
/// status and repeats no rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewStatus {
    Unknown,
    Pass,
    Overruled,
    Blocked,
}

/// A delivered finding stays unresolved until it has a disposition, and a disposition that
/// promises a fix (Act Before Ship or Bundle Anyway) needs resolution evidence too.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn finding_unresolved(disposed: bool, promises_fix: bool, resolved: bool) -> bool {
    !disposed || (promises_fix && !resolved)
}

/// A review blocks when it delivered a block without naming a finding, or any of its findings is
/// unresolved.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn review_blocking(block_verdict: bool, findings_empty: bool, any_unresolved: bool) -> bool {
    (block_verdict && findings_empty) || any_unresolved
}

/// Credited reviews cover a commit when the proposal selected review at all and at least that
/// many distinct contexts and perspectives were credited at that commit.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn review_covered(needed: u64, credited: u64) -> bool {
    (0 < needed) && (needed <= credited)
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn review_status(has_commit: bool, blocked: bool, covered: bool, delivered_block: bool) -> ReviewStatus {
    if !has_commit {
        ReviewStatus::Unknown
    } else if blocked {
        ReviewStatus::Blocked
    } else if !covered {
        ReviewStatus::Unknown
    } else if delivered_block {
        ReviewStatus::Overruled
    } else {
        ReviewStatus::Pass
    }
}

/// Offered to an idle worker with a free slot exactly when ready, untaken, unheld, no predecessor.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn offerable(idle: bool, free: bool, ready: bool, taken: bool, held: bool, predecessor: bool) -> bool {
    ((((idle && free) && ready) && !taken) && !held) && !predecessor
}

/// Idle seconds since the latest finished or waiting report; never negative.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn idle_seconds(report_at: u64, now: u64) -> u64 {
    now.saturating_sub(report_at)
}

/// Which takeable work goes first: work the commander spoke about after its latest report and the
/// latest change of its requirements or consumer, then work returning from a report or rejection, then
/// work of an open goal, then the rest. Equal ranks go oldest wait first, then by task id; prose never
/// decides.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn selection_rank(commander: bool, recovery: bool, goal: bool) -> u64 {
    if commander {
        0
    } else if recovery {
        1
    } else if goal {
        2
    } else {
        3
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Attention {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Owner" => Self::Owner,
            "Main" => Self::Main,
            "Commander" => Self::Commander,
            "None" => Self::None,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Owner => serde_json::json!(["Owner"]),
            Self::Main => serde_json::json!(["Main"]),
            Self::Commander => serde_json::json!(["Commander"]),
            Self::None => serde_json::json!(["None"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Level {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Ok" => Self::Ok,
            "Attention" => Self::Attention,
            "Unknown" => Self::Unknown,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Ok => serde_json::json!(["Ok"]),
            Self::Attention => serde_json::json!(["Attention"]),
            Self::Unknown => serde_json::json!(["Unknown"]),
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
impl crate::test_lean::Case for Effect {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Unobserved" => Self::Unobserved,
            "Improved" => Self::Improved,
            "Recurred" => Self::Recurred,
            "NotYet" => Self::NotYet,
            "Stopped" => Self::Stopped,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Unobserved => serde_json::json!(["Unobserved"]),
            Self::Improved => serde_json::json!(["Improved"]),
            Self::Recurred => serde_json::json!(["Recurred"]),
            Self::NotYet => serde_json::json!(["NotYet"]),
            Self::Stopped => serde_json::json!(["Stopped"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Work {
    fn read(value: &serde_json::Value) -> Self {
        Self { task: crate::test_lean::Case::read(&value[0]), mission: crate::test_lean::Case::read(&value[1]) }
    }
    fn show(&self) -> serde_json::Value {
        serde_json::json!([crate::test_lean::Case::show(&self.task), crate::test_lean::Case::show(&self.mission)])
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Asking {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Answered" => Self::Answered,
            "Withdrawn" => Self::Withdrawn,
            "Superseded" => Self::Superseded,
            "Stale" => Self::Stale,
            "Waiting" => Self::Waiting,
            "Yours" => Self::Yours,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Answered => serde_json::json!(["Answered"]),
            Self::Withdrawn => serde_json::json!(["Withdrawn"]),
            Self::Superseded => serde_json::json!(["Superseded"]),
            Self::Stale => serde_json::json!(["Stale"]),
            Self::Waiting => serde_json::json!(["Waiting"]),
            Self::Yours => serde_json::json!(["Yours"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Square {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Met" => Self::Met,
            "Unmet" => Self::Unmet,
            "Undecided" => Self::Undecided,
            "Dropped" => Self::Dropped,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Met => serde_json::json!(["Met"]),
            Self::Unmet => serde_json::json!(["Unmet"]),
            Self::Undecided => serde_json::json!(["Undecided"]),
            Self::Dropped => serde_json::json!(["Dropped"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Replacement {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Refuse" => Self::Refuse,
            "Reuse" => Self::Reuse,
            "Replace" => Self::Replace,
            "Fresh" => Self::Fresh,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Refuse => serde_json::json!(["Refuse"]),
            Self::Reuse => serde_json::json!(["Reuse"]),
            Self::Replace => serde_json::json!(["Replace"]),
            Self::Fresh => serde_json::json!(["Fresh"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for WaitRole {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Judge" => Self::Judge,
            "Session" => Self::Session,
            "OmitRow" => Self::OmitRow,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Judge => serde_json::json!(["Judge"]),
            Self::Session => serde_json::json!(["Session"]),
            Self::OmitRow => serde_json::json!(["OmitRow"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Turn {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Judge" => Self::Judge,
            "Worker" => Self::Worker,
            "Pickup" => Self::Pickup,
            "None" => Self::None,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Judge => serde_json::json!(["Judge"]),
            Self::Worker => serde_json::json!(["Worker"]),
            Self::Pickup => serde_json::json!(["Pickup"]),
            Self::None => serde_json::json!(["None"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Next {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Hold" => Self::Hold,
            "Queue" => Self::Queue,
            "Assess" => Self::Assess,
            "Resume" => Self::Resume,
            "Work" => Self::Work,
            "Take" => Self::Take,
            "None" => Self::None,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Hold => serde_json::json!(["Hold"]),
            Self::Queue => serde_json::json!(["Queue"]),
            Self::Assess => serde_json::json!(["Assess"]),
            Self::Resume => serde_json::json!(["Resume"]),
            Self::Work => serde_json::json!(["Work"]),
            Self::Take => serde_json::json!(["Take"]),
            Self::None => serde_json::json!(["None"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Since {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Report" => Self::Report,
            "Sortie" => Self::Sortie,
            "Reopened" => Self::Reopened,
            "None" => Self::None,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Report => serde_json::json!(["Report"]),
            Self::Sortie => serde_json::json!(["Sortie"]),
            Self::Reopened => serde_json::json!(["Reopened"]),
            Self::None => serde_json::json!(["None"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for WaitHolder {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Commander" => Self::Commander,
            "Main" => Self::Main,
            "Released" => Self::Released,
            "Unattributed" => Self::Unattributed,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Commander => serde_json::json!(["Commander"]),
            Self::Main => serde_json::json!(["Main"]),
            Self::Released => serde_json::json!(["Released"]),
            Self::Unattributed => serde_json::json!(["Unattributed"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for WaitEnd {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Waiting" => Self::Waiting,
            "Released" => Self::Released,
            "Resumed" => Self::Resumed,
            "Ended" => Self::Ended,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Waiting => serde_json::json!(["Waiting"]),
            Self::Released => serde_json::json!(["Released"]),
            Self::Resumed => serde_json::json!(["Resumed"]),
            Self::Ended => serde_json::json!(["Ended"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Status {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "YourDecision" => Self::YourDecision,
            "YourAssessment" => Self::YourAssessment,
            "QuestionStale" => Self::QuestionStale,
            "NewInput" => Self::NewInput,
            "KnowledgeStale" => Self::KnowledgeStale,
            "NeedsOwner" => Self::NeedsOwner,
            "YourAttention" => Self::YourAttention,
            "CommanderAttention" => Self::CommanderAttention,
            "MainToResolve" => Self::MainToResolve,
            "Work" => Self::Work(crate::test_lean::Case::read(&value[1])),
            "Awaiting" => Self::Awaiting,
            "Conversation" => Self::Conversation,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::YourDecision => serde_json::json!(["YourDecision"]),
            Self::YourAssessment => serde_json::json!(["YourAssessment"]),
            Self::QuestionStale => serde_json::json!(["QuestionStale"]),
            Self::NewInput => serde_json::json!(["NewInput"]),
            Self::KnowledgeStale => serde_json::json!(["KnowledgeStale"]),
            Self::NeedsOwner => serde_json::json!(["NeedsOwner"]),
            Self::YourAttention => serde_json::json!(["YourAttention"]),
            Self::CommanderAttention => serde_json::json!(["CommanderAttention"]),
            Self::MainToResolve => serde_json::json!(["MainToResolve"]),
            Self::Work(a0) => serde_json::json!(["Work", crate::test_lean::Case::show(a0)]),
            Self::Awaiting => serde_json::json!(["Awaiting"]),
            Self::Conversation => serde_json::json!(["Conversation"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Thread {
    fn read(value: &serde_json::Value) -> Self {
        Self { asked: crate::test_lean::Case::read(&value[0]), assessing: crate::test_lean::Case::read(&value[1]), outdated: crate::test_lean::Case::read(&value[2]), framed: crate::test_lean::Case::read(&value[3]), current: crate::test_lean::Case::read(&value[4]), raised: crate::test_lean::Case::read(&value[5]), published: crate::test_lean::Case::read(&value[6]), verified: crate::test_lean::Case::read(&value[7]), phase: crate::test_lean::Case::read(&value[8]), owned: crate::test_lean::Case::read(&value[9]), commander: crate::test_lean::Case::read(&value[10]), pending: crate::test_lean::Case::read(&value[11]) }
    }
    fn show(&self) -> serde_json::Value {
        serde_json::json!([crate::test_lean::Case::show(&self.asked), crate::test_lean::Case::show(&self.assessing), crate::test_lean::Case::show(&self.outdated), crate::test_lean::Case::show(&self.framed), crate::test_lean::Case::show(&self.current), crate::test_lean::Case::show(&self.raised), crate::test_lean::Case::show(&self.published), crate::test_lean::Case::show(&self.verified), crate::test_lean::Case::show(&self.phase), crate::test_lean::Case::show(&self.owned), crate::test_lean::Case::show(&self.commander), crate::test_lean::Case::show(&self.pending)])
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Mark {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Uncovered" => Self::Uncovered,
            "Recent" => Self::Recent,
            "Covered" => Self::Covered,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Uncovered => serde_json::json!(["Uncovered"]),
            Self::Recent => serde_json::json!(["Recent"]),
            Self::Covered => serde_json::json!(["Covered"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for ReviewStatus {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Unknown" => Self::Unknown,
            "Pass" => Self::Pass,
            "Overruled" => Self::Overruled,
            "Blocked" => Self::Blocked,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Unknown => serde_json::json!(["Unknown"]),
            Self::Pass => serde_json::json!(["Pass"]),
            Self::Overruled => serde_json::json!(["Overruled"]),
            Self::Blocked => serde_json::json!(["Blocked"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
pub fn rule(name: &str, args: &[serde_json::Value]) -> Option<serde_json::Value> {
    use crate::test_lean::Case;
    Some(match name {
        "finished" => finished(Case::read(&args[0])).show(),
        "phases" => phases().show(),
        "finished_phases" => finished_phases().show(),
        "decision_enabled" => decision_enabled(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "decision_push" => decision_push(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "work_finished" => work_finished(&<Vec<Phase>>::read(&args[0])).show(),
        "goal_closed" => goal_closed(Case::read(&args[0]), &<Vec<Phase>>::read(&args[1])).show(),
        "wip_room" => wip_room(Case::read(&args[0]), Case::read(&args[1])).show(),
        "retro_interval" => retro_interval(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "retro_due" => retro_due(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4])).show(),
        "fewer" => fewer(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "effect_seen" => effect_seen(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "effect_open" => effect_open(Case::read(&args[0])).show(),
        "retro_action" => retro_action(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "earlier" => earlier(Case::read(&args[0]), Case::read(&args[1])).show(),
        "frame_current" => frame_current(Case::read(&args[0]), Case::read(&args[1]), &<Vec<Option<u64>>>::read(&args[2])).show(),
        "named" => named(&<String>::read(&args[0]), &<Option<String>>::read(&args[1]), &<Vec<String>>::read(&args[2]), &<Vec<(String, String)>>::read(&args[3])).show(),
        "touches" => touches(&<Vec<String>>::read(&args[0]), &<Work>::read(&args[1])).show(),
        "concerned" => concerned(&<Vec<String>>::read(&args[0]), &<Vec<Work>>::read(&args[1])).show(),
        "asking" => asking(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4])).show(),
        "decides" => decides(Case::read(&args[0]), Case::read(&args[1])).show(),
        "goal_of" => goal_of(&<Option<String>>::read(&args[0]), &<Vec<String>>::read(&args[1]), &<Vec<Work>>::read(&args[2])).show(),
        "board_of" => board_of(&<Option<String>>::read(&args[0])).show(),
        "area_of" => area_of(&<Option<String>>::read(&args[0]), &<Vec<(String, String)>>::read(&args[1])).show(),
        "condition_square" => condition_square(Case::read(&args[0]), Case::read(&args[1])).show(),
        "unsettled" => unsettled(Case::read(&args[0])).show(),
        "successor" => successor(Case::read(&args[0]), Case::read(&args[1]), &<Option<String>>::read(&args[2]), &<Option<String>>::read(&args[3])).show(),
        "can_withdraw" => can_withdraw(Case::read(&args[0]), Case::read(&args[1])).show(),
        "replacement" => replacement(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "review_answers" => review_answers(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "possible_answer" => possible_answer(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "undecided" => undecided(&<String>::read(&args[0]), &<Option<String>>::read(&args[1]), &<Vec<String>>::read(&args[2]), Case::read(&args[3])).show(),
        "met" => met(&<Vec<Phase>>::read(&args[0])).show(),
        "dropped" => dropped(&<Vec<Phase>>::read(&args[0])).show(),
        "untouched" => untouched(Case::read(&args[0]), &<Vec<Phase>>::read(&args[1])).show(),
        "settled" => settled(Case::read(&args[0]), Case::read(&args[1])).show(),
        "wait_role" => wait_role(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "queue_step" => queue_step(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4]), Case::read(&args[5]), Case::read(&args[6])).show(),
        "pulse_turn" => pulse_turn(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "turn_next" => turn_next(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "turn_since" => turn_since(Case::read(&args[0]), Case::read(&args[1])).show(),
        "reopened_at" => reopened_at(Case::read(&args[0]), Case::read(&args[1])).show(),
        "pulse_before" => pulse_before(Case::read(&args[0]), Case::read(&args[1])).show(),
        "turn_who" => turn_who(Case::read(&args[0]), Case::read(&args[1]), &<String>::read(&args[2]), &<Option<String>>::read(&args[3])).show(),
        "former_main" => former_main(Case::read(&args[0]), Case::read(&args[1])).show(),
        "accepted_before" => accepted_before(Case::read(&args[0]), Case::read(&args[1])).show(),
        "latest_known" => latest_known(Case::read(&args[0]), Case::read(&args[1])).show(),
        "pulse_shown" => pulse_shown().show(),
        "dates_acceptance" => dates_acceptance(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "wait_holder" => wait_holder(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "wait_end" => wait_end(Case::read(&args[0])).show(),
        "wiki_outstanding" => wiki_outstanding(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "needs_new_proposal" => needs_new_proposal(Case::read(&args[0]), Case::read(&args[1])).show(),
        "assessing" => assessing(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4])).show(),
        "status" => status(&<Thread>::read(&args[0])).show(),
        "needs_me" => needs_me(&<Thread>::read(&args[0])).show(),
        "also_needs_me" => also_needs_me(&<Thread>::read(&args[0])).show(),
        "phase_label" => phase_label(Case::read(&args[0])).show(),
        "wiki_owed_label" => wiki_owed_label(&<String>::read(&args[0]), Case::read(&args[1])).show(),
        "work_label" => work_label(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4])).show(),
        "status_name" => status_name(Case::read(&args[0])).show(),
        "status_label" => status_label(Case::read(&args[0]), Case::read(&args[1])).show(),
        "mark" => mark(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "urgency" => urgency(Case::read(&args[0])).show(),
        "report_bound" => report_bound(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "finding_unresolved" => finding_unresolved(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "review_blocking" => review_blocking(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "review_covered" => review_covered(Case::read(&args[0]), Case::read(&args[1])).show(),
        "review_status" => review_status(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "offerable" => offerable(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4]), Case::read(&args[5])).show(),
        "idle_seconds" => idle_seconds(Case::read(&args[0]), Case::read(&args[1])).show(),
        "selection_rank" => selection_rank(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        _ => return None,
    })
}
