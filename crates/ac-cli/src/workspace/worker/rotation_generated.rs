// Generated from journal/spec/Rotation.lean.
/// A gap consumes its baseline. The first complete sample past the high mark only
/// re-establishes the baseline for that counter; an equal one may be a replay.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn comparable_counter(previous: u64, sample: u64, known: bool, present: bool) -> bool {
    (known && present) && (previous <= sample)
}

/// A verified delivered change needs a known product, independent acceptance, linked landing, review and gate
/// evidence, consumer confirmation with a nonblank observation, and a single delivery key. The
/// consumer's product marker is not required; it only names the product outcome in `namedChange`.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn verified_change(known: bool, accepted: bool, linked: bool, reviewed: bool, passed: bool, confirmed: bool, unique: bool) -> bool {
    (((((known && accepted) && linked) && reviewed) && passed) && confirmed) && unique
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn named_change(verified: bool, named: bool) -> bool {
    verified && named
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum UsageRole {
    Main,
    Worker,
    Subagent,
    Unknown,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn usage_role(child: bool, main: bool, work: bool) -> UsageRole {
    if child {
        UsageRole::Subagent
    } else if main {
        UsageRole::Main
    } else if work {
        UsageRole::Worker
    } else {
        UsageRole::Unknown
    }
}

/// A registered descendant cannot supply its own authority to its starter.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn usage_owner(child: bool, resolved: bool, main: bool, work: bool, starter_main: bool, starter_work: bool) -> UsageRole {
    if !resolved {
        UsageRole::Unknown
    } else if child {
        usage_role(false, starter_main, starter_work)
    } else {
        usage_role(false, main, work)
    }
}

/// A main tenure or work grant covers an observation from its start up to,
/// but not at, its end. Enrollment without a tenure covers nothing.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn held_at(start: u64, observed: u64, finish: Option<u64>) -> bool {
    (start <= observed) && !finish.is_some_and(|x| (x <= observed))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn advances(previous: u64, sample: u64) -> bool {
    previous < sample
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn comparable_week(start: u64, finish: u64, reset: u64, next_reset: u64) -> bool {
    (advances(start, finish) && (reset == next_reset)) && (finish < reset)
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn token_delta(previous: u64, sample: u64) -> u64 {
    sample.saturating_sub(previous)
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn fresh_input(inputs: u64, reads: u64) -> u64 {
    inputs.saturating_sub(reads)
}

/// Whether a machine can carry itself to another network. Power is no input: a laptop on its
/// charger still moves. Neither is a declared server role, which says how the machine is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mobility {
    Portable,
    Fixed,
    Unknown,
}

/// Each automatic start boundary takes a new reading. Portable peers and macOS require positive clearance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PeerNetwork {
    Manual,
    Unreadable,
    Unavailable,
    Expensive,
    Constrained,
    Allow,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn peer_network(restricted: bool, native: bool, mobility: Mobility, observed: bool, satisfied: bool, expensive: bool, constrained: bool) -> PeerNetwork {
    if restricted {
        PeerNetwork::Manual
    } else if !observed {
        if native || (mobility == Mobility::Portable) {
            PeerNetwork::Unreadable
        } else {
            PeerNetwork::Allow
        }
    } else if !satisfied {
        PeerNetwork::Unavailable
    } else if expensive {
        PeerNetwork::Expensive
    } else if constrained {
        PeerNetwork::Constrained
    } else {
        PeerNetwork::Allow
    }
}

/// Peer offers are point-in-time observations, never a lease on assigned work.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn offer_current(age_ms: u64, ahead_ms: u64) -> bool {
    (age_ms < 30000) && (ahead_ms < 30000)
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn peer_candidate(current: bool, fit: bool, mapped: bool, equipped: bool, authorized: bool, unoccupied: bool) -> bool {
    ((((current && fit) && mapped) && equipped) && authorized) && unoccupied
}

/// A fresh peer start has no session yet: it needs no prior work grant or capability list,
/// and the host must be unoccupied (`peerOccupies`).
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn peer_start(current: bool, fit: bool, mapped: bool, unoccupied: bool) -> bool {
    peer_candidate(current, fit, mapped, true, true, unoccupied)
}

/// Reassigning a thread cannot turn a cancelled or recalled window into an input target.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn peer_silent(cancelled: bool, revoked: bool) -> bool {
    cancelled || revoked
}

/// A peer session works one task until its first report or recall. A manual
/// worker can take a revision. Request replay precedes this decision.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn peer_can_take(peer: bool, reported: bool, revoked: bool) -> bool {
    !peer || !(reported || revoked)
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn peer_recall(registered: bool, cancelled: bool, exact_grant: bool, own_route: bool, reported: bool) -> bool {
    (((registered && cancelled) && exact_grant) && own_route) && !reported
}

/// Both observations are necessary even if only one prevents a new take.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn peer_recalled(revoked: bool, returned: bool, authorized: bool) -> bool {
    (revoked && returned) && !authorized
}

/// An older controller may already have let a reported worker take again.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn peer_occupies(active: bool, reported: bool, recalled: bool) -> bool {
    active || !(reported || recalled)
}

/// What a host's `reserve` gets, over all of its open rows. A row still reserved is replayed, so a
/// lost reply never opens a second reservation; any other occupying row makes the host busy; only a
/// host whose open rows all retire may get a fresh reservation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PeerReserve {
    Replay,
    Busy,
    Fresh,
    Stale,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn peer_reserve(any_reserved: bool, any_occupying: bool, nominated: bool) -> PeerReserve {
    if any_occupying {
        PeerReserve::Busy
    } else if any_reserved {
        if nominated {
            PeerReserve::Stale
        } else {
            PeerReserve::Replay
        }
    } else {
        PeerReserve::Fresh
    }
}

/// A slot alone cannot attest a start. Journal evidence takes precedence over launch records.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn peer_phase(reported: bool, taken: bool, reserved: bool, confirmed: bool) -> String {
    if reported {
        "reported".to_owned()
    } else if taken {
        "taken".to_owned()
    } else if reserved {
        "reserved".to_owned()
    } else if confirmed {
        "started".to_owned()
    } else {
        "held".to_owned()
    }
}

/// Explain a closed gate before task-specific waits. A retry deadline is actionable
/// even when other tasks require manual pickup. Each input describes the whole snapshot.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn peer_idle(enabled: bool, landing: bool, free: bool, backoff: bool, held: bool, exhausted: bool, manual: bool) -> String {
    if !enabled {
        "disabled".to_owned()
    } else if landing {
        "landing".to_owned()
    } else if !free {
        "full".to_owned()
    } else if backoff {
        "backoff".to_owned()
    } else if held {
        "held".to_owned()
    } else if exhausted {
        "exhausted".to_owned()
    } else if manual {
        "manual".to_owned()
    } else {
        "empty".to_owned()
    }
}

/// Scan the shared order until a checkout is present and no local slot holds the task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PeerPick {
    Unmapped,
    Held,
    Select,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn peer_pick(mapped: bool, held: bool, prior_hold: bool) -> PeerPick {
    if mapped && !held {
        PeerPick::Select
    } else if prior_hold || (mapped && held) {
        PeerPick::Held
    } else {
        PeerPick::Unmapped
    }
}

/// What the controller does with a reserved peer's registration. A registration that already
/// happened replays before switch and CLI checks unless peerHold protects the live pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PeerRegister {
    Refuse,
    Replay,
    Register,
}

/// Refusal tells even older peers to close the window. A changed provider
/// or missing registration reply gives no evidence that the window is safe to close.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn peer_hold(owned: bool, cancelled: bool, revoked: bool) -> bool {
    owned && (cancelled || revoked)
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn peer_register(owned: bool, registered: bool, enabled: bool, skipped: bool, basis_same: bool) -> PeerRegister {
    if !owned {
        PeerRegister::Refuse
    } else if registered {
        PeerRegister::Replay
    } else if (enabled && !skipped) && basis_same {
        PeerRegister::Register
    } else {
        PeerRegister::Refuse
    }
}

/// Only the reserving host finishes, and only after its pane is gone.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn peer_finish(owned: bool, gone: bool) -> bool {
    owned && gone
}

/// The controller counts silence only while it was itself up. A pass that finds its previous
/// pass more than `gapMs` ago starts observing again now; a short restart keeps the running
/// observation, so frequent installs never postpone it. A first pass reads its previous pass as 0.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn observing_since(alive_ms: u64, since_ms: u64, now_ms: u64, gap_ms: u64) -> u64 {
    if now_ms.saturating_sub(alive_ms) <= gap_ms {
        since_ms
    } else {
        now_ms
    }
}

/// A holder of work is silent only when the controller heard nothing from it for the whole
/// threshold and observed for at least that long.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn holder_silent(heard_ms: u64, since_ms: u64, now_ms: u64, threshold_ms: u64) -> bool {
    (threshold_ms <= now_ms.saturating_sub(heard_ms)) && (threshold_ms <= now_ms.saturating_sub(since_ms))
}

/// A start or a later assignment alone is never evidence of completed work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Delivery {
    pub unique_host: bool,
    pub matching_host: bool,
    pub matching_engine: bool,
    pub matching_task: bool,
    pub matching_owner: bool,
    pub matching_sortie: bool,
    pub delivered: bool,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn attributed(d: &Delivery) -> bool {
    (((((d.unique_host && d.matching_host) && d.matching_engine) && d.matching_task) && d.matching_owner) && d.matching_sortie) && d.delivered
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn test_marked(existing: bool, additional: bool) -> bool {
    existing || additional
}

/// A local start is automatic only when the controller confirmed that seat start.
/// A peer start is automatic only when the controller registered the peer's reservation
/// for the same session and task. Neither origin can borrow the other's evidence.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn automatic_delivery(local_host: bool, confirmed: bool, peer_registered: bool) -> bool {
    if local_host {
        confirmed
    } else {
        peer_registered
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn controller_recent(age_seconds: u64) -> bool {
    age_seconds < 30
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn replace_last(d: &Delivery, test: bool, previous: u64, reported: u64) -> bool {
    (attributed(d) && !test) && (previous < reported)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Pickup {
    Off,
    Unobserved,
    TestOnly,
    InUse,
}

/// `ready` says the start loop on this host was observed current. Only the local seat tick
/// is such an observation; a peer's timer is not observed, so a peer never reaches `inUse`.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn pickup(enabled: bool, ready: bool, fit: bool, automatic_work: bool, automatic_test: bool) -> Pickup {
    if !enabled {
        Pickup::Off
    } else if !ready {
        Pickup::Unobserved
    } else if fit && automatic_work {
        Pickup::InUse
    } else if automatic_test && !automatic_work {
        Pickup::TestOnly
    } else {
        Pickup::Unobserved
    }
}

/// A machine's configured CLI and whether its account has a usable quota observation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub id: String,
    pub enabled: bool,
    pub available: bool,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn enabled_for_rotation(configured: bool, skipped: bool) -> bool {
    configured && !skipped
}

/// Whether a skip entry reaches HOST: an entry without a host scope reaches every machine and a
/// scoped one only the machine it names.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn skip_covers(scope: &Option<String>, host: &str) -> bool {
    (*scope == *(&None)) || (*scope == *(&Some(host.to_owned())))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn reading_fresh(at_ms: u64, now_ms: u64, reset: Option<u64>) -> bool {
    ((now_ms.saturating_sub(at_ms) <= 1200000) && (at_ms.saturating_sub(now_ms) <= 120000)) && !reset.is_some_and(|x| (x <= now_ms))
}

/// A failed lookup belongs to the latest local collection, even when it
/// retained older windows. Repeating a survey cannot renew that collection.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn service_missing(survey_current: bool, failure_at: Option<u64>, now_ms: u64) -> bool {
    survey_current && failure_at.is_some_and(|t| reading_fresh(t, now_ms, None))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn refresh_due(elapsed_seconds: u64) -> bool {
    300 <= elapsed_seconds
}

/// A candidate is eligible only if the operator enabled it, quota is known positive,
/// and the observed login and launcher capability match.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn eligible(enabled: bool, quota: bool, login: bool) -> bool {
    (enabled && quota) && login
}

/// The quota input of `eligible`. A configured free route spends no Go balance, so it
/// starts while Go is exhausted or unknown; every other start needs a known positive balance.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn quota_admits(free_route: bool, positive: bool) -> bool {
    free_route || positive
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn usage_admits(free_route: bool, unreadable: bool, listed: bool, positive: bool) -> bool {
    quota_admits(free_route, positive) || (unreadable && listed)
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn named_admits(unreadable: bool, listed: bool) -> bool {
    usage_admits(false, unreadable, listed, !unreadable)
}

/// The paid Go model of the pair opens as the free model's fallback only with a known
/// positive Go balance; exhausted or unknown keeps the worker on the free model alone.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn go_fallback(free_route: bool, positive: bool) -> bool {
    free_route && positive
}

/// A CLI that needs a model route is offered only with one. An older peer reports no route
/// for OpenCode and would run its built-in Go default, so it is never chosen automatically.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn route_ready(needs_route: bool, free_route: bool) -> bool {
    !needs_route || free_route
}

/// After an observed free-limit 429, a running automatic OpenCode worker may continue on
/// its paired Go model only when the start opened Go and the current Go reading is fresh
/// and positive for the same login.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn free_limit_fallback(free_limit: bool, entry_go: bool, positive: bool, at_ms: u64, now_ms: u64, reset: Option<u64>) -> bool {
    ((free_limit && entry_go) && positive) && reading_fresh(at_ms, now_ms, reset)
}

/// A visible free-limit 429 on the current UTC day removes the free route from
/// selection; the paired Go route can still be chosen only with a positive Go reading.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn free_route_available(pair: bool, free_exhausted: bool) -> bool {
    pair && !free_exhausted
}

/// When today's free route is known exhausted, an entry that verified the Go fallback
/// starts on the Go model instead of the free model.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn go_first(free_exhausted: bool, fallback: bool) -> bool {
    free_exhausted && fallback
}

/// One traversal keeps the first eligible candidate and the first after the cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Walk {
    pub passed: bool,
    pub first: Option<String>,
    pub after: Option<String>,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn finish(result: &Walk) -> Option<String> {
    match (&result.after) {
        Some(id) => Some(id.to_owned()),
        None => result.first.to_owned(),
    }
}

/// Start immediately after the previous selection, wrapping to the first eligible candidate.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn choose(last: &Option<String>, candidates: &[Candidate]) -> Option<String> {
    finish(&candidates.iter().fold(Walk { passed: false, first: None, after: None }, |state, candidate| Walk { passed: state.passed || (*(&Some(candidate.id.to_owned())) == *last), first: if (candidate.enabled && candidate.available) && (*(&state.first) == *(&None)) {
            Some(candidate.id.to_owned())
        } else {
            state.first.to_owned()
        }, after: if ((state.passed && candidate.enabled) && candidate.available) && (*(&state.after) == *(&None)) {
            Some(candidate.id.to_owned())
        } else {
            state.after.to_owned()
        } }))
}

/// SMBIOS chassis type. An unlisted code gives no evidence that the machine is fixed.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn chassis_mobility(code: u64) -> Mobility {
    if (((((((code == 8) || (code == 9)) || (code == 10)) || (code == 11)) || (code == 14)) || (code == 30)) || (code == 31)) || (code == 32) {
        Mobility::Portable
    } else if (((((((((((((code == 3) || (code == 4)) || (code == 5)) || (code == 6)) || (code == 7)) || (code == 13)) || (code == 15)) || (code == 16)) || (code == 17)) || (code == 23)) || (code == 24)) || (code == 25)) || (code == 28)) || (code == 29) {
        Mobility::Fixed
    } else {
        Mobility::Unknown
    }
}

/// What the hardware says: a machine with its own battery moves whatever its chassis claims, and
/// without one the chassis decides; a virtual machine's "Other" chassis stays unknown, never fixed.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn observed_mobility(battery: bool, chassis: Mobility) -> Mobility {
    if battery {
        Mobility::Portable
    } else {
        chassis
    }
}

/// Seconds until this machine reads itself again: a portable one within a minute, because it may
/// have moved or changed power since; any other with the survey. The peer's network verdict joins
/// these inputs when its path is connected.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn observe_after(m: Mobility) -> u64 {
    match m {
        Mobility::Portable => 60,
        _ => 300,
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for UsageRole {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Main" => Self::Main,
            "Worker" => Self::Worker,
            "Subagent" => Self::Subagent,
            "Unknown" => Self::Unknown,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Main => serde_json::json!(["Main"]),
            Self::Worker => serde_json::json!(["Worker"]),
            Self::Subagent => serde_json::json!(["Subagent"]),
            Self::Unknown => serde_json::json!(["Unknown"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Mobility {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Portable" => Self::Portable,
            "Fixed" => Self::Fixed,
            "Unknown" => Self::Unknown,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Portable => serde_json::json!(["Portable"]),
            Self::Fixed => serde_json::json!(["Fixed"]),
            Self::Unknown => serde_json::json!(["Unknown"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for PeerNetwork {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Manual" => Self::Manual,
            "Unreadable" => Self::Unreadable,
            "Unavailable" => Self::Unavailable,
            "Expensive" => Self::Expensive,
            "Constrained" => Self::Constrained,
            "Allow" => Self::Allow,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Manual => serde_json::json!(["Manual"]),
            Self::Unreadable => serde_json::json!(["Unreadable"]),
            Self::Unavailable => serde_json::json!(["Unavailable"]),
            Self::Expensive => serde_json::json!(["Expensive"]),
            Self::Constrained => serde_json::json!(["Constrained"]),
            Self::Allow => serde_json::json!(["Allow"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for PeerReserve {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Replay" => Self::Replay,
            "Busy" => Self::Busy,
            "Fresh" => Self::Fresh,
            "Stale" => Self::Stale,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Replay => serde_json::json!(["Replay"]),
            Self::Busy => serde_json::json!(["Busy"]),
            Self::Fresh => serde_json::json!(["Fresh"]),
            Self::Stale => serde_json::json!(["Stale"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for PeerPick {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Unmapped" => Self::Unmapped,
            "Held" => Self::Held,
            "Select" => Self::Select,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Unmapped => serde_json::json!(["Unmapped"]),
            Self::Held => serde_json::json!(["Held"]),
            Self::Select => serde_json::json!(["Select"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for PeerRegister {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Refuse" => Self::Refuse,
            "Replay" => Self::Replay,
            "Register" => Self::Register,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Refuse => serde_json::json!(["Refuse"]),
            Self::Replay => serde_json::json!(["Replay"]),
            Self::Register => serde_json::json!(["Register"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Delivery {
    fn read(value: &serde_json::Value) -> Self {
        Self { unique_host: crate::test_lean::Case::read(&value[0]), matching_host: crate::test_lean::Case::read(&value[1]), matching_engine: crate::test_lean::Case::read(&value[2]), matching_task: crate::test_lean::Case::read(&value[3]), matching_owner: crate::test_lean::Case::read(&value[4]), matching_sortie: crate::test_lean::Case::read(&value[5]), delivered: crate::test_lean::Case::read(&value[6]) }
    }
    fn show(&self) -> serde_json::Value {
        serde_json::json!([crate::test_lean::Case::show(&self.unique_host), crate::test_lean::Case::show(&self.matching_host), crate::test_lean::Case::show(&self.matching_engine), crate::test_lean::Case::show(&self.matching_task), crate::test_lean::Case::show(&self.matching_owner), crate::test_lean::Case::show(&self.matching_sortie), crate::test_lean::Case::show(&self.delivered)])
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Pickup {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Off" => Self::Off,
            "Unobserved" => Self::Unobserved,
            "TestOnly" => Self::TestOnly,
            "InUse" => Self::InUse,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Off => serde_json::json!(["Off"]),
            Self::Unobserved => serde_json::json!(["Unobserved"]),
            Self::TestOnly => serde_json::json!(["TestOnly"]),
            Self::InUse => serde_json::json!(["InUse"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Candidate {
    fn read(value: &serde_json::Value) -> Self {
        Self { id: crate::test_lean::Case::read(&value[0]), enabled: crate::test_lean::Case::read(&value[1]), available: crate::test_lean::Case::read(&value[2]) }
    }
    fn show(&self) -> serde_json::Value {
        serde_json::json!([crate::test_lean::Case::show(&self.id), crate::test_lean::Case::show(&self.enabled), crate::test_lean::Case::show(&self.available)])
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Walk {
    fn read(value: &serde_json::Value) -> Self {
        Self { passed: crate::test_lean::Case::read(&value[0]), first: crate::test_lean::Case::read(&value[1]), after: crate::test_lean::Case::read(&value[2]) }
    }
    fn show(&self) -> serde_json::Value {
        serde_json::json!([crate::test_lean::Case::show(&self.passed), crate::test_lean::Case::show(&self.first), crate::test_lean::Case::show(&self.after)])
    }
}

#[cfg(test)]
#[rustfmt::skip]
pub fn rule(name: &str, args: &[serde_json::Value]) -> Option<serde_json::Value> {
    use crate::test_lean::Case;
    Some(match name {
        "comparable_counter" => comparable_counter(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "verified_change" => verified_change(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4]), Case::read(&args[5]), Case::read(&args[6])).show(),
        "named_change" => named_change(Case::read(&args[0]), Case::read(&args[1])).show(),
        "usage_role" => usage_role(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "usage_owner" => usage_owner(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4]), Case::read(&args[5])).show(),
        "held_at" => held_at(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "advances" => advances(Case::read(&args[0]), Case::read(&args[1])).show(),
        "comparable_week" => comparable_week(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "token_delta" => token_delta(Case::read(&args[0]), Case::read(&args[1])).show(),
        "fresh_input" => fresh_input(Case::read(&args[0]), Case::read(&args[1])).show(),
        "peer_network" => peer_network(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4]), Case::read(&args[5]), Case::read(&args[6])).show(),
        "offer_current" => offer_current(Case::read(&args[0]), Case::read(&args[1])).show(),
        "peer_candidate" => peer_candidate(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4]), Case::read(&args[5])).show(),
        "peer_start" => peer_start(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "peer_silent" => peer_silent(Case::read(&args[0]), Case::read(&args[1])).show(),
        "peer_can_take" => peer_can_take(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "peer_recall" => peer_recall(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4])).show(),
        "peer_recalled" => peer_recalled(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "peer_occupies" => peer_occupies(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "peer_reserve" => peer_reserve(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "peer_phase" => peer_phase(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "peer_idle" => peer_idle(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4]), Case::read(&args[5]), Case::read(&args[6])).show(),
        "peer_pick" => peer_pick(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "peer_hold" => peer_hold(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "peer_register" => peer_register(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4])).show(),
        "peer_finish" => peer_finish(Case::read(&args[0]), Case::read(&args[1])).show(),
        "observing_since" => observing_since(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "holder_silent" => holder_silent(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "attributed" => attributed(&<Delivery>::read(&args[0])).show(),
        "test_marked" => test_marked(Case::read(&args[0]), Case::read(&args[1])).show(),
        "automatic_delivery" => automatic_delivery(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "controller_recent" => controller_recent(Case::read(&args[0])).show(),
        "replace_last" => replace_last(&<Delivery>::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "pickup" => pickup(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4])).show(),
        "enabled_for_rotation" => enabled_for_rotation(Case::read(&args[0]), Case::read(&args[1])).show(),
        "skip_covers" => skip_covers(&<Option<String>>::read(&args[0]), &<String>::read(&args[1])).show(),
        "reading_fresh" => reading_fresh(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "service_missing" => service_missing(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "refresh_due" => refresh_due(Case::read(&args[0])).show(),
        "eligible" => eligible(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "quota_admits" => quota_admits(Case::read(&args[0]), Case::read(&args[1])).show(),
        "usage_admits" => usage_admits(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "named_admits" => named_admits(Case::read(&args[0]), Case::read(&args[1])).show(),
        "go_fallback" => go_fallback(Case::read(&args[0]), Case::read(&args[1])).show(),
        "route_ready" => route_ready(Case::read(&args[0]), Case::read(&args[1])).show(),
        "free_limit_fallback" => free_limit_fallback(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4]), Case::read(&args[5])).show(),
        "free_route_available" => free_route_available(Case::read(&args[0]), Case::read(&args[1])).show(),
        "go_first" => go_first(Case::read(&args[0]), Case::read(&args[1])).show(),
        "finish" => finish(&<Walk>::read(&args[0])).show(),
        "choose" => choose(&<Option<String>>::read(&args[0]), &<Vec<Candidate>>::read(&args[1])).show(),
        "chassis_mobility" => chassis_mobility(Case::read(&args[0])).show(),
        "observed_mobility" => observed_mobility(Case::read(&args[0]), Case::read(&args[1])).show(),
        "observe_after" => observe_after(Case::read(&args[0])).show(),
        _ => return None,
    })
}
