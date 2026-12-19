import Lean
import Translate
import Emit
import Worker.Observation

namespace AcWorker

/-- Trust is granted only by recorded consent for this machine and agent. A pre-existing entry
is never owned by ac, and revocation removes only an entry ac previously added. -/
def trustAdd (consented present : Bool) : Bool := consented && !present
def trustRemove (consented owned unchanged : Bool) : Bool := !consented && owned && unchanged

/-- A waiting sortie or explicitly requested reported repair may be restarted only after an
authorized newer message, once its old worker is gone. A registered next name is not retried. -/
def resume (eligible newer held registered : Bool) : Bool :=
  eligible && newer && !held && !registered

/-- Two attempts for one exact report and trigger, reset only by a changed basis. -/
def retryAllowed (sameBasis : Bool) (attempts : Nat) : Bool :=
  !sameBasis || attempts < 2

/-- Definite no-window failures are retried with a bounded delay. -/
def retryDelay (failures : Nat) : Nat :=
  if failures < 2 then 2 else 8

/-- Per-task seat cooldown, independent of no-window resume attempts. -/
inductive SeatRetry where
  | first | second | third | capped
  deriving DecidableEq, Repr

def seatRetry (n : Nat) : SeatRetry :=
  if n == 1 then .first else if n == 2 then .second else if n == 3 then .third else .capped

def seatSeconds : SeatRetry → Nat
  | .first => 8
  | .second => 60
  | .third => 300
  | .capped => 900

def seatDelay (n : Nat) := seatSeconds (seatRetry n)

theorem seat_delay_schedule (n : Nat) (positive : 0 < n) :
    (seatDelay n = 8 ↔ n = 1) ∧ (seatDelay n = 60 ↔ n = 2) ∧
    (seatDelay n = 300 ↔ n = 3) ∧ (seatDelay n = 900 ↔ 4 ≤ n) ∧
    seatDelay (min n 4) = seatDelay n ∧ seatDelay n ≤ 900 := by
  by_cases h : n ≤ 3
  · have : n = 1 ∨ n = 2 ∨ n = 3 := by omega
    rcases this with rfl | rfl | rfl <;> decide
  · simp [seatDelay, seatRetry, seatSeconds, show min n 4 = 4 by omega,
      show n ≠ 1 by omega, show n ≠ 2 by omega, show n ≠ 3 by omega, show 4 ≤ n by omega]

def retryDue (now deadline : Nat) : Bool := deadline ≤ now

theorem retry_waits_exactly_until_the_deadline (now deadline : Nat) :
    retryDue now deadline = false ↔ now < deadline := by
  simp [retryDue]

/-- A ready task must also be released by its goal, have a usable route and be free of
a take, hold, open predecessor question or automatic installation incident. -/
def seatCandidate (ready taken held predecessor routed incident goalAllows : Bool) : Bool :=
  ready && !taken && !held && !predecessor && routed && !incident && goalAllows

theorem seat_candidate_exact (ready taken held predecessor routed incident goalAllows : Bool) :
    seatCandidate ready taken held predecessor routed incident goalAllows = true ↔
      ready = true ∧ taken = false ∧ held = false ∧ predecessor = false ∧
      routed = true ∧ incident = false ∧ goalAllows = true := by
  simp [seatCandidate, and_assoc]

/-- Ask only what the journal can decide, granting every remaining condition. -/
def seatPossible (ready taken held : Bool) : Bool :=
  seatCandidate ready taken held false true false true

/-- Before looking up the thread we may assume no hold. A known hold must be real. -/
theorem favorable_facts_bound_every_candidate
    (ready taken knownHeld held predecessor routed incident goalAllows : Bool)
    (sound : knownHeld = true → held = true)
    (h : seatPossible ready taken knownHeld = false) :
    seatCandidate ready taken held predecessor routed incident goalAllows = false := by
  cases ready <;> cases taken <;> cases knownHeld <;> simp_all [seatPossible, seatCandidate]

/-- What one seat-loop tick may do. `start` opens one interactive session; `idle` starts
nothing. Landing priority applies within the repository. -/
inductive SeatAct where
  | idle | start
  deriving Repr, DecidableEq

/-- A start needs an enabled loop, no landing pending, a free slot and takeable work. -/
def landingFull (count : Nat) : Bool := 2 < count

theorem threshold : landingFull 2 = false ∧ landingFull 3 = true := by decide

def seatAct (enabled landingPending freeSlot hasWork : Bool) : SeatAct :=
  if enabled && !landingPending && freeSlot && hasWork then .start else .idle

theorem a_disabled_loop_starts_nothing (landingPending freeSlot hasWork : Bool) :
    seatAct false landingPending freeSlot hasWork = .idle := by simp [seatAct]

theorem landing_outranks_a_new_start (enabled freeSlot hasWork : Bool) :
    seatAct enabled true freeSlot hasWork = .idle := by simp [seatAct]

theorem a_full_loop_needs_no_board (enabled landingPending hasWork : Bool) :
    seatAct enabled landingPending false hasWork = .idle := by simp [seatAct]

theorem a_loop_without_work_needs_no_board (enabled landingPending freeSlot : Bool) :
    seatAct enabled landingPending freeSlot false = .idle := by simp [seatAct]

theorem an_enabled_loop_with_slot_and_work_starts (enabled freeSlot hasWork : Bool)
    (h : enabled = true) (f : freeSlot = true) (w : hasWork = true) :
    seatAct enabled false freeSlot hasWork = .start := by simp [seatAct, h, f, w]

def loadAdmits (loadPerMille : Nat) : Bool := loadPerMille ≤ 2000
theorem load_admits_iff (loadPerMille : Nat) :
    loadAdmits loadPerMille = true ↔ loadPerMille ≤ 2000 := by simp [loadAdmits]
def loadFresh (ageMs aheadMs : Nat) : Bool := ageMs ≤ 60000 && aheadMs ≤ 120000
theorem load_fresh_iff (ageMs aheadMs : Nat) :
    loadFresh ageMs aheadMs = true ↔ ageMs ≤ 60000 ∧ aheadMs ≤ 120000 := by simp [loadFresh]
def gateRetryAllowed (attempts : Nat) : Bool := attempts < 1
theorem gate_retry_allowed_iff (attempts : Nat) :
    gateRetryAllowed attempts = true ↔ attempts = 0 := by simp [gateRetryAllowed]
def platformAdmits (needsLinux linux known : Bool) : Bool := !needsLinux || (known && linux)
theorem platform_admits_iff (needsLinux linux known : Bool) :
    platformAdmits needsLinux linux known = true ↔ (needsLinux = false ∨ (known = true ∧ linux = true)) := by
  cases needsLinux <;> cases linux <;> cases known <;> decide
def taskPriority (visible : Bool) : Nat := if visible then 2 else 1
def priorityBefore (a b : Nat) : Bool := b < a
theorem higher_priority_comes_first (a b : Bool) :
    priorityBefore (taskPriority a) (taskPriority b) = true ↔ a = true ∧ b = false := by
  cases a <;> cases b <;> decide

theorem retry_delay_is_bounded (failures : Nat) : retryDelay failures ≤ 8 := by
  unfold retryDelay
  split <;> simp_all

theorem retry_is_bounded (attempts : Nat) (h : attempts ≥ 2) :
    retryAllowed true attempts = false := by simp [retryAllowed, Nat.not_lt.mpr h]

theorem resume_needs_new_message_and_a_released_worker
    (eligible newer held registered : Bool) :
    resume eligible newer held registered = true ↔
      eligible = true ∧ newer = true ∧ held = false ∧ registered = false := by
  cases eligible <;> cases newer <;> cases held <;> cases registered <;> decide

theorem trust_never_added_without_consent (present : Bool) :
    trustAdd false present = false := by simp [trustAdd]

theorem trust_removal_requires_ownership_and_unchanged_entry (consented owned unchanged : Bool) :
    trustRemove consented owned unchanged = true ↔
      consented = false ∧ owned = true ∧ unchanged = true := by
  cases consented <;> cases owned <;> cases unchanged <;> decide

/-- What a pass knows of one worker session. `gone`: overlord lists no pane with the recorded id
whose process is the recorded shell or, while it runs, the agent that `enter` started; `matching`:
that pane's directory is the recorded one; `marked`: the exit mark exists; `registered`: its grant
is recorded; `certain`: the pane shows an agent with an exact session id; `exited`: the exit status
is written; `taken`, `reported`: the session took its task and reported it; `rested`: the agent
ended a turn and waits with no question open; `dirty`: the slot holds uncommitted work;
`assigned`: the task's conversation is assigned to this session; `alive`: the pane runs this
session's agent (not only its shell); `closing`: a claim-bound close intent was recorded before a
pane whose composer cannot be read was closed, reconciling a gone pane as ended. -/
structure Facts where
  gone : Bool
  matching : Bool
  marked : Bool
  registered : Bool
  certain : Bool
  exited : Bool
  taken : Bool
  reported : Bool
  rested : Bool
  dirty : Bool
  assigned : Bool
  alive : Bool
  closing : Bool

/-- A restart key follows the same attempt, its live route and the revision created by assignment. -/
def restartKey (attempt routed : Bool) (before current : Nat) (sameGeneration : Bool) : Bool :=
  attempt && routed && before < current && current == before + 1 && sameGeneration

open AcJournal (Phase)

/-- Work can only restart through a new claim once it leaves the live phases. -/
def idle : Phase → Bool
  | .ready | .cancelled | .accepted => true
  | _ => false

def committedDelivery (delivered committed : Bool) : Bool := delivered && committed

/-- In the same generation, a repair can also end by rejection without a revision.
A paused task can be cancelled without first returning to ready. -/
def overtaken (phase : Phase) (repair paused shipped : Bool) (before current : Nat)
    (sameGeneration : Bool) : Bool :=
  sameGeneration && idle phase && before ≤ current &&
    (if repair then shipped else
      paused && (match phase with
        | .cancelled => true
        | .ready => decide (before < current)
        | _ => false))

/-- Compare the journal outcome before applying the revision and generation checks.
An absent or unrecognized outcome never authorizes cleanup. -/
def reportOvertaken (phase : Phase) (repair : Bool) (outcome : String) (committed : Bool)
    (before current : Nat) (same : Bool) : Bool :=
  overtaken phase repair (outcome == "waiting" || outcome == "uncertain")
    (committedDelivery (outcome == "delivered") committed) before current same

theorem report_overtaken_iff (phase : Phase) (repair : Bool) (outcome : String)
    (committed : Bool) (b n : Nat) (same : Bool) :
    reportOvertaken phase repair outcome committed b n same = true ↔
      same = true ∧ idle phase = true ∧ b ≤ n ∧
      ((repair = true ∧ outcome = "delivered" ∧ committed = true) ∨
       (repair = false ∧ (outcome = "waiting" ∨ outcome = "uncertain") ∧
         (phase = .cancelled ∨ (phase = .ready ∧ b < n)))) := by
  cases repair <;> cases phase <;>
    simp [reportOvertaken, overtaken, committedDelivery, idle, and_assoc]

theorem both_waits_are_overtaken_together (phase : Phase) (repair committed : Bool)
    (b n : Nat) (same : Bool) :
    reportOvertaken phase repair "waiting" committed b n same =
      reportOvertaken phase repair "uncertain" committed b n same := by
  rfl
theorem a_rejected_repair_is_overtaken (n : Nat) :
    overtaken .ready true false true n n true = true := by simp [overtaken, idle]

theorem a_rejected_wait_needs_a_revision (n : Nat) (p : Bool) :
    overtaken .ready false p false n n true = false := by simp [overtaken, idle]

theorem a_repair_needs_a_delivered_committed_report (phase : Phase) (p d c : Bool) (b n : Nat)
    (missing : d = false ∨ c = false) : overtaken phase true p (committedDelivery d c) b n true = false := by
  rcases missing with h | h <;> simp [overtaken, committedDelivery, h]

theorem a_new_generation_is_never_overtaken (phase : Phase) (r p d : Bool) (b n : Nat) :
    overtaken phase r p d b n false = false := by simp [overtaken]

theorem live_work_is_never_overtaken (phase : Phase) (r p d same : Bool) (b n : Nat)
    (live : idle phase = false) : overtaken phase r p d b n same = false := by
  simp [overtaken, live]

theorem closing_work_displaces_its_pending_restart (n : Nat) :
    overtaken .cancelled false true false n n true = true ∧
    overtaken .cancelled true false true n n true = true ∧
    overtaken .accepted true false true n n true = true := by
  simp [overtaken, idle]

/-- Leaving reported for ready without a new revision is exactly the consumer's reject. -/
theorem reported_to_ready_at_the_same_revision_is_a_reject (s next : AcJournal.State)
    (i : AcJournal.Input) (h : AcJournal.step s i = some next) (from_reported : s.phase = .reported)
    (to_ready : next.phase = .ready) (same : next.revision = s.revision) : i.action = .reject := by
  cases s with
  | mk phase revision generation =>
    cases next with
    | mk nphase nrevision ngeneration =>
      simp only at from_reported to_ready same
      subst from_reported to_ready same
      cases a : i.action <;>
        simp_all [AcJournal.step, AcJournal.allowed, AcJournal.advance, AcJournal.bump,
          AcJournal.Action.rule] <;>
        split at h <;> simp_all <;> omega

/-- One step that keeps the generation leaves an idle task idle: only a claim, which starts another
    generation, resumes work. With the assignment fence, which accepts a restart only while its
    report is latest and the task waits or is reported, this keeps an overtaken attempt from being
    assigned at that step. -/
theorem idle_stays_idle_within_a_generation (s next : AcJournal.State) (i : AcJournal.Input)
    (h : AcJournal.step s i = some next) (rest : idle s.phase = true)
    (same : next.generation = s.generation) : idle next.phase = true := by
  cases s with
  | mk phase revision generation =>
    cases next with
    | mk nphase nrevision ngeneration =>
      simp only at rest same ⊢
      subst same
      cases a : i.action <;> cases phase <;> cases nphase <;>
        simp_all [idle, AcJournal.step, AcJournal.allowed, AcJournal.advance, AcJournal.bump,
          AcJournal.Action.rule] <;>
        split at h <;> simp_all <;> omega

/-- `referenced`: a Git ref reaches the slot's HEAD, so releasing the slot cannot strand the
    checked-out commit after the pane was closed and the grant revoked. -/
def restartEvidence (exact ready keyless unowned samePane referenced : Bool) : Bool :=
  exact && ready && keyless && unowned && samePane && referenced

/-- The original registration can outlive its assignment opportunity. -/
def displaced (f : Facts) (proven : Bool) : Bool :=
  proven && !f.marked && !f.dirty && !f.taken && !f.assigned &&
    (f.gone || (f.matching && (f.certain || f.exited)))

/-- A detected trust prompt is actionable only in the still-running recorded startup pane. -/
def trustAlert (f : Facts) (child detected : Bool) : Bool :=
  !f.registered && !f.exited && f.matching && !f.certain && child && detected

theorem no_trust_alert_without_a_detected_dialog (f : Facts) (child : Bool) :
    trustAlert f child false = false := by simp [trustAlert]

/-- An unmarked reported worker needs a recorded exit even while assigned.
A failed pane listing can look empty while the agent still runs. -/
def stand (f : Facts) : Standing :=
  if f.gone then
    if f.marked || f.closing || (if f.reported then f.exited else f.assigned && (!f.taken || f.exited)) then
      (if f.dirty then .leftWork else .released)
    else .vanished
  else if f.assigned && !f.alive && f.exited && f.matching then
    (if f.marked then .ended else if f.dirty then .leftWork else .released)
  else if !f.matching then .foreign
  else if f.marked then (if f.taken && !f.reported then .owing else .ended)
  else if !f.registered then (if f.exited then .died else if f.certain then .seen else .unseen)
  else if f.reported || (f.rested && !f.taken) then
    (if f.exited || f.rested then .finished else .finishing)
  else if f.exited then .quit
  else if f.rested then .stalled
  else .working

/-- What one pass does; `exit` types the exit text and marks it once typed, and `look` does nothing
and fails so that a person looks. -/
inductive Act where
  | wait | register | exit | close | release | look
  deriving Repr, DecidableEq

def Standing.act : Standing → Act
  | .released => .release
  | .ended => .close
  | .seen => .register
  | .finished => .exit
  | .unseen => .wait
  | .finishing => .wait
  | .retiring => .wait
  | .working => .wait
  | _ => .look

/-- Within the same inventory, a later claim or a release ends this stamp. -/
def claimEnded (stamp current : Nat) (held : Bool) : Bool :=
  decide (stamp < current) || (stamp == current && !held)

theorem current_holder_survives (n : Nat) : claimEnded n n true = false := by simp [claimEnded]

theorem ended_stays_ended (stamp current : Nat) (held : Bool)
    (ended : claimEnded stamp current held = true) :
    claimEnded stamp current false = true ∧ claimEnded stamp (current + 1) true = true := by
  simp [claimEnded] at *
  omega

/-- The counter and board effects of one refused exit. -/
structure ExitRefusal where
  count : Nat
  blocked : Bool
  deriving Repr, DecidableEq

/-- Only consecutive refusals for the same reason carry over. -/
def exitRefusal (old : Option String) (prior : Option Nat) (reason : String) : ExitRefusal :=
  match old == some reason, prior with
  | true, some n =>
    ⟨match AcJournal.bump n true with | some next => next | none => AcJournal.limit,
      decide (2 ≤ n)⟩
  | _, _ => ⟨1, false⟩

theorem exit_refusal_exact (old : Option String) (prior : Option Nat) (reason : String) :
    let step := exitRefusal old prior reason
    (step.blocked = true ↔ 3 ≤ step.count) ∧
    step.count = min AcJournal.limit (if old = some reason then prior.getD 0 + 1 else 1) := by
  have enough : 3 ≤ AcJournal.limit := by decide
  cases prior <;> by_cases h : old = some reason <;>
    simp [exitRefusal, h, AcJournal.bump] <;> grind

/-- Cancellation never authorizes input. Only a recorded exit and a missing
pane together can release the recalled peer, subject to the clean tree check.
The same exit evidence permits finish after a lost registration reply. -/
def peerStand (f : Facts) (retiring : Bool) : Standing :=
  if retiring || (!f.registered && f.gone && f.exited) then
    if !f.gone then .retiring
    else if !f.exited then .vanished
    else if f.dirty then .leftWork else .released
  else stand f

theorem recalled_peer_release (f : Facts) :
    (peerStand f true).act = .release ↔ f.gone = true ∧ f.exited = true ∧ f.dirty = false := by
  unfold peerStand
  grind [Standing.act]

theorem lost_reply_cleanup (f : Facts) (unconfirmed : f.registered = false)
    (gone : f.gone = true) (exited : f.exited = true) (clean : f.dirty = false) :
    (peerStand f false).act = .release := by
  simp [peerStand, unconfirmed, gone, exited, clean, Standing.act]

theorem cancelled_peer_holds_live_pane (f : Facts) (live : f.gone = false) :
    (peerStand f true).act = .wait := by simp [peerStand, live, Standing.act]

/-- Losing an assignment says nothing about a draft in the running CLI. -/
def restartStanding (gone exited rested pending : Bool) : Standing :=
  if exited then (if gone then .released else .ended)
  else if pending then .exitPending
  else if gone then .vanished
  else if rested then .finished else .working

theorem restart_cleanup_needs_exit (gone exited rested pending : Bool) :
    let act := (restartStanding gone exited rested pending).act
    ((act = .close ∨ act = .release) ↔ exited = true) ∧
    (act = .exit ↔ gone = false ∧ exited = false ∧ rested = true ∧ pending = false) := by
  cases gone <;> cases exited <;> cases rested <;> cases pending <;> decide

def Standing.says : Standing → String
  | .released => "Ended: the pane is gone and the slot is released"
  | .leftWork => "Look: the session ended and its slot holds uncommitted work"
  | .vanished => "Look: the pane is gone and no exit was typed"
  | .foreign => "Look: the pane is no longer in the recorded directory"
  | .owing => "Look: the exit was typed while taken work is unreported"
  | .ended => "Ended: closing the pane"
  | .died => "Look: the agent exited before it was registered"
  | .seen => "Registering the session overlord reports"
  | .unseen => "Waiting: overlord reports no exact session id yet; a dialog in the pane looks the same"
  | .finished => "Typing the exit text: the work is reported or nothing was taken"
  | .retiring => "Waiting: the peer keeps its slot until its agent exits"
  | .finishing => "Waiting: the work is reported and the agent is still in its turn"
  | .exitPending => "Look: exit reserved, child exit unconfirmed. Check the worker before acting."
  | .quit => "Look: the agent exited without a report"
  | .stalled => "Look: CLI state is idle and taken work has no report"
  | .working => "Waiting: the agent is working"

local macro "facts" : tactic => `(tactic| (intro f; unfold stand; grind [Standing.act]))

theorem a_session_is_registered_exactly_when_its_matching_pane_shows_a_certain_running_agent :
    ∀ f : Facts, (stand f).act = .register ↔ f.gone = false ∧ f.matching = true ∧
      f.marked = false ∧ f.registered = false ∧ f.exited = false ∧ f.certain = true := by facts

theorem the_exit_is_typed_exactly_for_a_registered_session_that_reported_or_rests_untaken :
    ∀ f : Facts, (stand f).act = .exit ↔ f.gone = false ∧ f.matching = true ∧ f.marked = false ∧
      f.registered = true ∧ (f.reported = true ∧ (f.exited = true ∨ f.rested = true) ∨
        f.reported = false ∧ f.rested = true ∧ f.taken = false) ∧
      (f.assigned = false ∨ f.alive = true ∨ f.exited = false) := by facts

theorem a_pane_is_closed_exactly_when_marked_matching_and_owing_no_report :
    ∀ f : Facts, (stand f).act = .close ↔ f.gone = false ∧ f.matching = true ∧ f.marked = true ∧
      ((f.assigned = true ∧ f.alive = false ∧ f.exited = true) ∨ (f.taken = false ∨ f.reported = true)) := by facts

theorem a_slot_is_released_exactly_after_its_dead_pane_is_gone_with_no_uncommitted_work :
    ∀ f : Facts, (stand f).act = .release ↔ f.dirty = false ∧ ((f.gone = true ∧ (f.marked = true ∨ f.closing = true ∨ (f.reported = false ∧ f.assigned = true ∧ (f.taken = false ∨ f.exited = true)) ∨ (f.reported = true ∧ f.exited = true))) ∨ (f.gone = false ∧ f.matching = true ∧ f.assigned = true ∧ f.alive = false ∧ f.exited = true ∧ f.marked = false)) := by
  facts

/-- A missing pane cannot establish exit after a take, a report or loss of assignment. -/
theorem a_missing_pane_alone_never_releases_a_worker :
    ∀ f : Facts, f.gone = true → f.marked = false → f.closing = false → (f.taken = true ∨ f.reported = true ∨ f.assigned = false) → f.exited = false →
      (stand f).act ≠ .release := by facts

theorem a_recorded_close_intent_releases_a_clean_gone_pane (f : Facts)
    (gone : f.gone = true) (closing : f.closing = true) (clean : f.dirty = false) :
    (stand f).act = .release := by
  simp [stand, gone, closing, clean, Standing.act]

theorem a_pass_waits_exactly_for_an_unseen_or_unrested_agent_and_otherwise_acts_or_asks_a_person :
    ∀ f : Facts, (stand f).act = .wait ↔ f.gone = false ∧ f.matching = true ∧ f.marked = false ∧
      f.exited = false ∧ (f.registered = false ∧ f.certain = false ∨
        f.registered = true ∧ f.rested = false) := by facts

rust_module rules where
  emit_fn trustAdd
  emit_fn trustRemove
  emit_fn resume
  emit_fn retryAllowed
  emit_fn retryDelay
  emit_type SeatRetry
  emit_fn seatRetry
  emit_fn seatSeconds
  emit_fn retryDue
  emit_fn seatCandidate
  emit_fn seatPossible
  emit_type SeatAct "#[derive(serde::Serialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_fn landingFull
  emit_fn seatAct
  emit_fn loadAdmits
  emit_fn loadFresh
  emit_fn gateRetryAllowed
  emit_fn platformAdmits
  emit_fn taskPriority
  emit_fn priorityBefore
  emit_type Facts
  emit_fn restartKey
  emit_fn idle
  emit_fn committedDelivery
  emit_fn overtaken
  emit_fn reportOvertaken
  emit_fn restartEvidence
  emit_fn displaced
  emit_fn trustAlert
  emit_type Standing "#[derive(serde::Serialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_fn stand
  emit_fn claimEnded
  emit_type ExitRefusal
  emit_fn exitRefusal
  emit_fn peerStand
  emit_fn restartStanding
  emit_type Idle "#[derive(serde::Serialize, serde::Deserialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_fn advance
  emit_fn firstStage
  emit_fn idleTime
  emit_fn observable
  emit_fn observation
  emit_fn limitAlert
  emit_fn limitNotice
  emit_fn limitEpisode
  emit_type Act "#[derive(serde::Serialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_fn Standing.act
  emit_fn Standing.says

def rustSource : String := "// Generated from journal/spec/Worker.lean.\n" ++ "use crate::journal::generated::{Phase, bump, limit};\n" ++ rules.rust

end AcWorker
