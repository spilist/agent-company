import Rotation.Usage
import Lean
import Translate

namespace AcRotation

/-- A machine's configured CLI and whether its account has a usable quota observation. -/
structure Candidate where
  id : String
  enabled : Bool
  available : Bool
  deriving Repr, DecidableEq

def enabledForRotation (configured skipped : Bool) : Bool := configured && !skipped

def readingFresh (atMs nowMs : Nat) (reset : Option Nat) : Bool :=
  nowMs - atMs ≤ 1200000 && atMs - nowMs ≤ 120000 && !reset.any (· ≤ nowMs)

theorem reading_fresh_iff (atMs nowMs : Nat) (reset : Option Nat) :
    readingFresh atMs nowMs reset = true ↔
      nowMs ≤ atMs + 1200000 ∧ atMs ≤ nowMs + 120000 ∧ ∀ t ∈ reset, nowMs < t := by
  cases reset <;> simp [readingFresh] <;> omega

/-- A failed lookup belongs to the latest local collection, even when it
retained older windows. Repeating a survey cannot renew that collection. -/
def serviceMissing (surveyCurrent : Bool) (failureAt : Option Nat) (nowMs : Nat) : Bool :=
  surveyCurrent && failureAt.any (fun t => readingFresh t nowMs none)

theorem service_missing_iff (survey nowMs : Nat) (failureAt : Option Nat) :
    serviceMissing (readingFresh survey nowMs none) failureAt nowMs = true ↔
      nowMs ≤ survey + 1200000 ∧ survey ≤ nowMs + 120000 ∧
      ∃ t, failureAt = some t ∧ nowMs ≤ t + 1200000 ∧ t ≤ nowMs + 120000 := by
  cases failureAt <;> simp [serviceMissing, reading_fresh_iff, and_assoc]

def refreshDue (elapsedSeconds : Nat) : Bool := 300 ≤ elapsedSeconds

theorem skipped_never_enabled (configured : Bool) :
    enabledForRotation configured true = false := by simp [enabledForRotation]

theorem refresh_every_five_minutes :
    refreshDue 299 = false ∧ refreshDue 300 = true := by decide

/-- Whether a machine can carry itself to another network. Power is no input: a laptop on its
charger still moves. Neither is a declared server role, which says how the machine is used. -/
inductive Mobility where
  | portable | fixed | unknown
  deriving Repr, DecidableEq

/-- SMBIOS chassis type. An unlisted code gives no evidence that the machine is fixed. -/
def chassisMobility (code : Nat) : Mobility :=
  if code == 8 || code == 9 || code == 10 || code == 11 || code == 14 ||
      code == 30 || code == 31 || code == 32 then .portable
  else if code == 3 || code == 4 || code == 5 || code == 6 || code == 7 || code == 13 ||
      code == 15 || code == 16 || code == 17 || code == 23 || code == 24 || code == 25 ||
      code == 28 || code == 29 then .fixed
  else .unknown

theorem chassis_partition (code : Nat) :
    (chassisMobility code = .portable ↔ 8 ≤ code ∧ code ≤ 11 ∨ code = 14 ∨ 30 ≤ code ∧ code ≤ 32) ∧
    (chassisMobility code = .fixed ↔ 3 ≤ code ∧ code ≤ 7 ∨ code = 13 ∨ 15 ≤ code ∧ code ≤ 17 ∨
      23 ≤ code ∧ code ≤ 25 ∨ 28 ≤ code ∧ code ≤ 29) ∧
    (chassisMobility code = .unknown ↔ code ∈ [0,1,2,12,18,19,20,21,22,26,27] ∨ 32 < code) := by
  unfold chassisMobility
  repeat' split
  all_goals simp_all <;> omega

/-- What the hardware says: a machine with its own battery moves whatever its chassis claims, and
without one the chassis decides; a virtual machine's "Other" chassis stays unknown, never fixed. -/
def observedMobility (battery : Bool) (chassis : Mobility) : Mobility :=
  if battery then .portable else chassis

theorem a_battery_server_still_moves (chassis : Mobility) :
    observedMobility true chassis = .portable := by
  cases chassis <;> rfl

theorem an_unknown_chassis_without_a_battery_stays_unknown :
    observedMobility false .unknown = .unknown := rfl

/-- Seconds until this machine reads itself again: a portable one within a minute, because it may
have moved or changed power since; any other with the survey. The peer's network verdict joins
these inputs when its path is connected. -/
def observeAfter (m : Mobility) : Nat :=
  match m with
  | .portable => 60
  | _ => 300

theorem a_portable_machine_looks_again_within_a_minute : observeAfter .portable = 60 := rfl

theorem a_staying_machine_reads_itself_with_the_survey (m : Mobility) (stays : m ≠ .portable) :
    refreshDue (observeAfter m) = true := by
  cases m <;> simp_all [observeAfter, refreshDue]

/-- A candidate is eligible only if the operator enabled it, quota is known positive,
and the observed login and launcher capability match. -/
def eligible (enabled quota login : Bool) : Bool := enabled && quota && login

theorem only_enabled_with_quota_and_matching_login_is_eligible (enabled quota login : Bool) :
    eligible enabled quota login = true ↔ enabled = true ∧ quota = true ∧ login = true := by
  cases enabled <;> cases quota <;> cases login <;> decide

/-- The quota input of `eligible`. A configured free route spends no Go balance, so it
starts while Go is exhausted or unknown; every other start needs a known positive balance. -/
def quotaAdmits (freeRoute positive : Bool) : Bool := freeRoute || positive

theorem without_a_free_route_quota_is_unchanged (positive : Bool) :
    quotaAdmits false positive = positive := by cases positive <;> rfl

theorem a_free_route_starts_without_known_go_balance :
    quotaAdmits true false = true := rfl

/-- The usage input of `eligible` for one start. A route whose usage ac cannot read, such as a
CLI profile billed by another provider, opens without a reading only when this host's own
allowlist names its account; every other start keeps `quotaAdmits`. -/
def usageAdmits (freeRoute unreadable listed positive : Bool) : Bool :=
  quotaAdmits freeRoute positive || (unreadable && listed)

theorem a_readable_route_gains_nothing_from_listing (freeRoute listed positive : Bool) :
    usageAdmits freeRoute false listed positive = quotaAdmits freeRoute positive := by
  cases freeRoute <;> cases positive <;> rfl

theorem an_unlisted_unreadable_route_is_unchanged (freeRoute positive : Bool) :
    usageAdmits freeRoute true false positive = quotaAdmits freeRoute positive := by
  cases freeRoute <;> cases positive <;> rfl

theorem a_listed_unreadable_route_starts_without_a_reading :
    usageAdmits false true true false = true := rfl

/-- The paid Go model of the pair opens as the free model's fallback only with a known
positive Go balance; exhausted or unknown keeps the worker on the free model alone. -/
def goFallback (freeRoute positive : Bool) : Bool := freeRoute && positive

theorem entry_fallback_iff (freeRoute selectedPositive entryPositive : Bool)
    (atMs nowMs : Nat) (reset : Option Nat) :
    goFallback (goFallback freeRoute selectedPositive) (entryPositive && readingFresh atMs nowMs reset) = true ↔
      freeRoute = true ∧ selectedPositive = true ∧ entryPositive = true ∧
      nowMs ≤ atMs + 1200000 ∧ atMs ≤ nowMs + 120000 ∧ ∀ t ∈ reset, nowMs < t := by
  simp [goFallback, reading_fresh_iff, and_assoc]

/-- A CLI that needs a model route is offered only with one. An older peer reports no route
for OpenCode and would run its built-in Go default, so it is never chosen automatically. -/
def routeReady (needsRoute freeRoute : Bool) : Bool := !needsRoute || freeRoute

theorem a_cli_without_its_route_is_never_ready (configured : Bool) :
    (configured && routeReady true false) = false := by cases configured <;> rfl

theorem a_cli_without_a_route_requirement_is_unchanged (freeRoute : Bool) :
    routeReady false freeRoute = true := rfl

/-- One traversal keeps the first eligible candidate and the first after the cursor. -/
structure Walk where
  passed : Bool
  first : Option String
  after : Option String
  deriving Repr, DecidableEq

def finish (result : Walk) : Option String :=
  match result.after with
  | some id => some id
  | none => result.first

/-- Start immediately after the previous selection, wrapping to the first eligible candidate. -/
def choose (last : Option String) (candidates : List Candidate) : Option String :=
  finish (candidates.foldl (fun state candidate =>
    { passed := state.passed || some candidate.id == last
      first := if candidate.enabled && candidate.available && state.first == none then some candidate.id else state.first
      after := if state.passed && candidate.enabled && candidate.available && state.after == none then some candidate.id else state.after })
    { passed := false, first := none, after := none })

theorem no_candidates_yields_no_selection (last : Option String) : choose last [] = none := by
  simp [choose, finish]


theorem unavailable_head_off_cursor (last : Option String) (c : Candidate) (rest : List Candidate)
    (unavailable : c.available = false) (offCursor : some c.id ≠ last) :
    choose last (c :: rest) = choose last rest := by
  have skipped : (some c.id == last) = false := by simp [offCursor]
  simp [choose, unavailable, skipped]

theorem disabled_singleton_is_not_selected (last : Option String) (c : Candidate)
    (disabled : c.enabled = false) : choose last [c] = none := by
  simp [choose, finish, disabled]

theorem eligible_singleton_is_selected (last : Option String) (c : Candidate)
    (enabled : c.enabled = true) (available : c.available = true) :
    choose last [c] = some c.id := by
  simp [choose, finish, enabled, available]

theorem rotation_advances_from_first_to_second (a b : String) :
    choose (some a) [⟨a, true, true⟩, ⟨b, true, true⟩] = some b := by
  simp [choose, finish]

theorem rotation_wraps_from_second_to_first (a b : String) (distinct : a ≠ b) :
    choose (some b) [⟨a, true, true⟩, ⟨b, true, true⟩] = some a := by
  simp [choose, finish, distinct]

/-- A start or a later assignment alone is never evidence of completed work. -/
structure Delivery where
  uniqueHost : Bool
  matchingHost : Bool
  matchingEngine : Bool
  matchingTask : Bool
  matchingOwner : Bool
  matchingSortie : Bool
  delivered : Bool
  deriving Repr, DecidableEq

def attributed (d : Delivery) : Bool :=
  d.uniqueHost && d.matchingHost && d.matchingEngine && d.matchingTask &&
  d.matchingOwner && d.matchingSortie && d.delivered

def testMarked (existing additional : Bool) : Bool := existing || additional

/-- A local start is automatic only when the controller confirmed that seat start.
A peer start is automatic only when the controller registered the peer's reservation
for the same session and task. Neither origin can borrow the other's evidence. -/
def automaticDelivery (localHost confirmed peerRegistered : Bool) : Bool :=
  if localHost then confirmed else peerRegistered

def controllerRecent (ageSeconds : Nat) : Bool := ageSeconds < 30

def replaceLast (d : Delivery) (test : Bool) (previous reported : Nat) : Bool :=
  attributed d && !test && previous < reported

theorem test_never_replaces_work (d : Delivery) (previous reported : Nat) :
    replaceLast d true previous reported = false := by simp [replaceLast]

theorem another_engine_never_counts (d : Delivery) (h : d.matchingEngine = false) :
    attributed d = false := by simp [attributed, h]

inductive Pickup where
  | off | unobserved | testOnly | inUse
  deriving Repr, DecidableEq

/-- `ready` says the start loop on this host was observed current. Only the local seat tick
is such an observation; a peer's timer is not observed, so a peer never reaches `inUse`. -/
def pickup (enabled ready fit automaticWork automaticTest : Bool) : Pickup :=
  if !enabled then .off
  else if !ready then .unobserved
  else if fit && automaticWork then .inUse
  else if automaticTest && !automaticWork then .testOnly
  else .unobserved

theorem disabled_overrides_history (fit work test : Bool) :
    pickup false true fit work test = .off := by simp [pickup]

theorem stalled_controller_cannot_claim_use (fit work test : Bool) :
    pickup true false fit work test = .unobserved := by simp [pickup]

theorem use_requires_fit_and_automatic_work (enabled ready fit work test : Bool) :
    pickup enabled ready fit work test = .inUse → ready = true ∧ fit = true ∧ work = true := by
  cases ready <;> cases enabled <;> cases fit <;> cases work <;> cases test <;> decide

theorem local_delivery_never_uses_peer_evidence (peerRegistered : Bool) :
    automaticDelivery true false peerRegistered = false := by simp [automaticDelivery]

theorem peer_delivery_needs_peer_registration (confirmed : Bool) :
    automaticDelivery false confirmed false = false := by simp [automaticDelivery]

/-- Peer offers are point-in-time observations, never a lease on assigned work. -/
def offerCurrent (ageMs aheadMs : Nat) : Bool :=
  ageMs < 30000 && aheadMs < 30000

def peerCandidate (current fit mapped equipped authorized unoccupied : Bool) : Bool :=
  current && fit && mapped && equipped && authorized && unoccupied

theorem an_old_offer_cannot_claim (ageMs aheadMs : Nat) (old : 30000 ≤ ageMs)
    (fit mapped equipped authorized unoccupied : Bool) :
    peerCandidate (offerCurrent ageMs aheadMs) fit mapped equipped authorized unoccupied = false := by
  simp [peerCandidate, offerCurrent, Nat.not_lt.mpr old]

theorem peer_requires_all_observations (current fit mapped equipped authorized unoccupied : Bool) :
    peerCandidate current fit mapped equipped authorized unoccupied = true ↔
    current = true ∧ fit = true ∧ mapped = true ∧ equipped = true ∧
    authorized = true ∧ unoccupied = true := by
  simp [peerCandidate, and_assoc]


/-- A fresh peer start has no session yet: it needs no prior work grant or capability list,
and the host must be unoccupied (`peerOccupies`). -/
def peerStart (current fit mapped unoccupied : Bool) : Bool :=
  peerCandidate current fit mapped true true unoccupied

theorem peer_start_is_a_peer_candidate (current fit mapped unoccupied : Bool) :
    peerStart current fit mapped unoccupied =
      peerCandidate current fit mapped true true unoccupied := rfl

theorem an_old_offer_cannot_reserve (ageMs aheadMs : Nat) (old : 30000 ≤ ageMs)
    (fit mapped unoccupied : Bool) :
    peerStart (offerCurrent ageMs aheadMs) fit mapped unoccupied = false := by
  simp [peerStart, peerCandidate, offerCurrent, Nat.not_lt.mpr old]

/-- Reassigning a thread cannot turn a cancelled or recalled window into an input target. -/
def peerSilent (cancelled revoked : Bool) : Bool := cancelled || revoked

theorem peer_input_requires_both (cancelled revoked : Bool) :
    peerSilent cancelled revoked = false ↔ cancelled = false ∧ revoked = false := by
  simp [peerSilent]

/-- A peer session works one task until its first report or recall. A manual
worker can take a revision. Request replay precedes this decision. -/
def peerCanTake (peer reported revoked : Bool) : Bool :=
  !peer || !(reported || revoked)

theorem peer_can_take_iff (peer reported revoked : Bool) :
    peerCanTake peer reported revoked = true ↔ peer = false ∨ (reported = false ∧ revoked = false) := by
  simp [peerCanTake]

def peerRecall (registered cancelled exactGrant ownRoute reported : Bool) : Bool :=
  registered && cancelled && exactGrant && ownRoute && !reported

theorem recall_requires_cancelled_owner (r c g o p : Bool) :
    peerRecall r c g o p = true ↔ r = true ∧ c = true ∧ g = true ∧ o = true ∧ p = false := by
  simp [peerRecall, and_assoc]

/-- Both observations are necessary even if only one prevents a new take. -/
def peerRecalled (revoked returned authorized : Bool) : Bool :=
  revoked && returned && !authorized

/-- An older controller may already have let a reported worker take again. -/
def peerOccupies (active reported recalled : Bool) : Bool :=
  active || !(reported || recalled)

theorem retirement_requires_evidence (a p v r w : Bool) :
    peerOccupies a p (peerRecalled v r w) = false ↔
      a = false ∧ (p = true ∨ (v = true ∧ r = true ∧ w = false)) := by
  cases p <;> simp [peerOccupies, peerRecalled, and_assoc]

/-- What a host's `reserve` gets, over all of its open rows. A row still reserved is replayed, so a
lost reply never opens a second reservation; any other occupying row makes the host busy; only a
host whose open rows all retire may get a fresh reservation. -/
inductive PeerReserve where
  | replay | busy | fresh | stale
  deriving Repr, DecidableEq

def peerReserve (anyReserved anyOccupying nominated : Bool) : PeerReserve :=
  if anyOccupying then .busy
  else if anyReserved then (if nominated then .stale else .replay)
  else .fresh

theorem discovery_recovers_a_reserved_row :
    peerReserve true false false = .replay := rfl

theorem a_nomination_never_replays (reserved occupied : Bool) :
    peerReserve reserved occupied true ≠ .replay := by
  cases reserved <;> cases occupied <;> decide

theorem a_fresh_reservation_needs_no_occupying_row (reserved occupied nominated : Bool) :
    peerReserve reserved occupied nominated = .fresh → reserved = false ∧ occupied = false := by
  cases reserved <;> cases occupied <;> cases nominated <;> decide

theorem retiring_workers_never_block_a_fresh_reservation :
    peerReserve false (peerOccupies false true false) true = .fresh := rfl

/-- A slot alone cannot attest a start. Journal evidence takes precedence over launch records. -/
def peerPhase (reported taken reserved confirmed : Bool) : String :=
  if reported then "reported"
  else if taken then "taken"
  else if reserved then "reserved"
  else if confirmed then "started"
  else "held"

theorem started_requires_confirmation (reported taken reserved confirmed : Bool) :
    peerPhase reported taken reserved confirmed = "started" → confirmed = true := by
  cases reported <;> cases taken <;> cases reserved <;> cases confirmed <;> decide

/-- Explain a closed gate before task-specific waits. A retry deadline is actionable
even when other tasks require manual pickup. Each input describes the whole snapshot. -/
def peerIdle (enabled landing free backoff held exhausted manual : Bool) : String :=
  if !enabled then "disabled"
  else if landing then "landing"
  else if !free then "full"
  else if backoff then "backoff"
  else if held then "held"
  else if exhausted then "exhausted"
  else if manual then "manual"
  else "empty"

theorem backoff_precedes_manual (held exhausted : Bool) :
    peerIdle true false true true held exhausted true = "backoff" := rfl

/-- Scan the shared order until a checkout is present and no local slot holds the task. -/
inductive PeerPick where
  | unmapped | held | select
  deriving Repr, DecidableEq

def peerPick (mapped held priorHold : Bool) : PeerPick :=
  if mapped && !held then .select
  else if priorHold || (mapped && held) then .held
  else .unmapped

theorem pick_requires_local_fit (mapped held priorHold : Bool) :
    peerPick mapped held priorHold = .select ↔ mapped = true ∧ held = false := by
  cases mapped <;> cases held <;> cases priorHold <;> decide

theorem a_later_missing_checkout_keeps_the_hold (held : Bool) :
    peerPick false held true = .held := by cases held <;> decide

/-- Refusal tells even older peers to close the window. A changed provider
or missing registration reply gives no evidence that the window is safe to close. -/
def peerHold (owned cancelled revoked : Bool) : Bool :=
  owned && (cancelled || revoked)

theorem cancelled_registration_holds (revoked : Bool) :
    peerHold true true revoked = true := by simp [peerHold]

/-- What the controller does with a reserved peer's registration. A registration that already
happened replays before switch and CLI checks unless peerHold protects the live pane. -/
inductive PeerRegister where
  | refuse | replay | register
  deriving Repr, DecidableEq

def peerRegister (owned registered enabled skipped basisSame : Bool) : PeerRegister :=
  if !owned then .refuse
  else if registered then .replay
  else if enabled && !skipped && basisSame then .register
  else .refuse

theorem another_host_never_registers (registered enabled skipped basisSame : Bool) :
    peerRegister false registered enabled skipped basisSame = .refuse := by
  simp [peerRegister]

theorem replay_precedes_the_switch (skipped basisSame : Bool) :
    peerRegister true true false skipped basisSame = .replay := by
  simp [peerRegister]

theorem off_or_skipped_never_registers (registered enabled skipped basisSame : Bool)
    (gate : enabled = false ∨ skipped = true) :
    peerRegister true registered enabled skipped basisSame = .register → False := by
  rcases gate with h | h <;> cases registered <;> simp [peerRegister, h]

/-- Only the reserving host finishes, and only after its pane is gone. -/
def peerFinish (owned gone : Bool) : Bool := owned && gone

theorem a_live_pane_never_finishes (owned : Bool) : peerFinish owned false = false := by
  simp [peerFinish]

theorem another_host_never_finishes (gone : Bool) : peerFinish false gone = false := by
  simp [peerFinish]

/-- Each automatic start boundary takes a new reading. Only macOS requires native path facts. -/
inductive PeerNetwork where
  | manual | unreadable | unavailable | expensive | constrained | allow
  deriving Repr, DecidableEq

def peerNetwork (restricted native observed satisfied expensive constrained : Bool) : PeerNetwork :=
  if restricted then .manual
  else if !native then .allow
  else if !observed then .unreadable
  else if !satisfied then .unavailable
  else if expensive then .expensive
  else if constrained then .constrained
  else .allow

theorem native_admission (r o s e c : Bool) :
    peerNetwork r true o s e c = .allow ↔
      r = false ∧ o = true ∧ s = true ∧ e = false ∧ c = false := by
  cases r <;> cases o <;> cases s <;> cases e <;> cases c <;> decide

rust_module rules where
  emit_fn comparableCounter
  emit_fn productChange
  emit_type UsageRole "#[derive(serde::Serialize)]\n#[serde(rename_all = \"lowercase\")]"
  emit_fn usageRole
  emit_fn usageOwner
  emit_fn heldAt
  emit_fn advances
  emit_fn comparableWeek
  emit_fn tokenDelta
  emit_fn freshInput
  emit_type PeerNetwork "#[derive(serde::Serialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_fn peerNetwork
  emit_fn offerCurrent
  emit_fn peerCandidate
  emit_fn peerStart
  emit_fn peerSilent
  emit_fn peerCanTake
  emit_fn peerRecall
  emit_fn peerRecalled
  emit_fn peerOccupies
  emit_type PeerReserve "#[derive(serde::Serialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_fn peerReserve
  emit_fn peerPhase
  emit_fn peerIdle
  emit_type PeerPick "#[derive(serde::Serialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_fn peerPick
  emit_type PeerRegister "#[derive(serde::Serialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_fn peerHold
  emit_fn peerRegister
  emit_fn peerFinish
  emit_type Delivery
  emit_fn attributed
  emit_fn testMarked
  emit_fn automaticDelivery
  emit_fn controllerRecent
  emit_fn replaceLast
  emit_type Pickup "#[derive(serde::Serialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_fn pickup
  emit_type Candidate
  emit_fn enabledForRotation
  emit_fn readingFresh
  emit_fn serviceMissing
  emit_fn refreshDue
  emit_fn eligible
  emit_fn quotaAdmits
  emit_fn usageAdmits
  emit_fn goFallback
  emit_fn routeReady
  emit_type Walk
  emit_fn finish
  emit_fn choose
  emit_type Mobility "#[derive(serde::Serialize, serde::Deserialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_fn chassisMobility
  emit_fn observedMobility
  emit_fn observeAfter

def rustSource : String := "// Generated from journal/spec/Rotation.lean.\n" ++ rules.rust
end AcRotation
