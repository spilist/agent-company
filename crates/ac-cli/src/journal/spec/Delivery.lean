import Lean

namespace AcDelivery

inductive Availability where
  | idle | busy | question | unavailable
  deriving Repr, DecidableEq, BEq

def availabilities : List Availability := [.idle, .busy, .question, .unavailable]

def canStart (availability : Availability) : Bool := availability == .idle

theorem only_observed_idle_can_start (availability : Availability) :
    canStart availability = true ↔ availability = .idle := by
  cases availability <;> decide

/-- A conversation is due when a non-automated author wrote unread input (`direct`) or its
oldest unread input has waited at least the conversation's hold. -/
def due (hold age : Nat) (direct : Bool) : Bool := direct || hold ≤ age

def claimable (availability : Availability) (hold age : Nat) (direct : Bool) : Bool :=
  canStart availability && due hold age direct

theorem held_input_is_not_claimed_early (availability : Availability) (hold age : Nat)
    (early : age < hold) : claimable availability hold age false = false := by
  simp [claimable, due]; intro _; omega

theorem direct_input_is_never_held (hold age : Nat) : due hold age true = true := by simp [due]

theorem without_a_hold_every_input_is_due (age : Nat) (direct : Bool) :
    due 0 age direct = true := by simp [due]

theorem a_due_conversation_starts_as_before (availability : Availability) (hold age : Nat)
    (direct : Bool) (isDue : due hold age direct = true) :
    claimable availability hold age direct = canStart availability := by simp [claimable, isDue]

theorem waiting_never_postpones_due_input (hold age later : Nat) (direct : Bool)
    (isDue : due hold age direct = true) (after : age ≤ later) : due hold later direct = true := by
  simp [due] at *; rcases isDue with h | h
  · exact Or.inl h
  · exact Or.inr (by omega)

def Availability.name : Availability → String
  | .idle => "Idle" | .busy => "Busy" | .question => "Question" | .unavailable => "Unavailable"

inductive Phase where
  | pending | uncertain | submitted | received | stale | retryable
  deriving Repr, DecidableEq, BEq

inductive Action where
  | begin | submit | receive | invalidate | retry
  deriving Repr, DecidableEq, BEq

inductive Guard where
  | identity | routed | resolver | notSubmitted | quiescent
  deriving Repr, DecidableEq, BEq

def phases : List Phase := [.pending, .uncertain, .submitted, .received, .stale, .retryable]
def actions : List Action := [.begin, .submit, .receive, .invalidate, .retry]
def guards : List Guard := [.identity, .routed, .resolver, .notSubmitted, .quiescent]

def blocks (phase : Phase) (current received conflict : Bool) : Bool :=
  current && (conflict || (!received && (phase == .uncertain || phase == .submitted)))

theorem uncertain_input_blocks_another_batch : blocks .uncertain true false false = true := by rfl
theorem submitted_input_blocks_another_batch : blocks .submitted true false false = true := by rfl
theorem separate_receipts_allow_new_input (phase : Phase) : blocks phase true true false = false := by
  simp [blocks]
theorem a_recovery_conflict_blocks_new_input (phase : Phase) (received : Bool) :
    blocks phase true received true = true := by simp [blocks]

def step (phase : Phase) (action : Action) (facts : Guard → Bool) : Option Phase :=
  match phase, action with
  | .pending, .begin => if facts .identity && facts .routed then some .uncertain else none
  | .uncertain, .submit => if facts .identity then some .submitted else none
  | .received, .submit => if facts .identity then some .received else none
  | .stale, .submit => if facts .identity then some .stale else none
  | .retryable, .submit => if facts .identity then some .retryable else none
  | .uncertain, .receive | .submitted, .receive =>
    if facts .identity then some (if facts .routed then .received else .stale) else none
  | .pending, .invalidate | .uncertain, .invalidate | .submitted, .invalidate =>
    if !facts .routed then some .stale else none
  | .uncertain, .retry =>
    if facts .resolver && facts .notSubmitted && facts .quiescent && facts .routed then some .retryable else none
  | _, _ => none

theorem begin_requires_current_identity (phase : Phase) (facts : Guard → Bool)
    (h : step phase .begin facts = some .uncertain) :
    phase = .pending ∧ facts .identity = true ∧ facts .routed = true := by
  cases phase <;> simp_all [step, Bool.and_eq_true]

theorem uncertain_cannot_begin_again (facts : Guard → Bool) :
    step .uncertain .begin facts = none := by rfl

theorem submitted_cannot_begin_again (facts : Guard → Bool) :
    step .submitted .begin facts = none := by rfl

theorem a_late_submission_receipt_does_not_undo_reading (facts : Guard → Bool)
    (h : facts .identity = true) : step .received .submit facts = some .received := by
  simp [step, h]

theorem receipt_requires_current_identity (phase : Phase) (facts : Guard → Bool)
    (h : step phase .receive facts = some .received) :
    facts .identity = true ∧ facts .routed = true := by
  cases phase <;> cases hi : facts .identity <;> cases hr : facts .routed <;>
    simp_all [step]

theorem retry_requires_separate_authority_and_evidence (phase : Phase) (facts : Guard → Bool)
    (h : step phase .retry facts = some .retryable) :
    phase = .uncertain ∧ facts .resolver = true ∧ facts .notSubmitted = true ∧
      facts .quiescent = true ∧ facts .routed = true := by
  cases phase <;> simp_all [step, Bool.and_eq_true]

theorem receipt_can_reconcile_a_lost_submission_response :
    step .uncertain .receive (fun _ => true) = some .received := by rfl

theorem a_late_receipt_is_stale :
    step .submitted .receive (fun g => g != .routed) = some .stale := by decide

/-- How an attempt reads to a person: one left unresolved on a route that has since been replaced
reads as stale, whatever phase it stopped in. -/
def shown (phase : Phase) (current : Bool) : Phase :=
  if !current && (phase == .uncertain || phase == .submitted) then .stale else phase

theorem an_unresolved_attempt_on_a_replaced_route_reads_as_stale :
    shown .uncertain false = .stale ∧ shown .submitted false = .stale := by decide

theorem an_attempt_on_the_current_route_reads_as_its_phase (phase : Phase) :
    shown phase true = phase := by simp [shown]

theorem a_received_attempt_always_reads_as_received (current : Bool) :
    shown .received current = .received := by cases current <;> decide

/-- What an attempt's reader is told beside its phase. -/
inductive Note where
  | paused | unread | read | acknowledged | none
  deriving Repr, DecidableEq, BEq

def notes : List Note := [.paused, .unread, .read, .acknowledged, .none]

def note (phase : Phase) (current received : Bool) : Note :=
  if current && phase == .uncertain && !received then .paused
  else if current && phase == .submitted && !received then .unread
  else if phase == .received then .read
  else if received then .acknowledged
  else .none

theorem resend_is_said_to_pause_only_where_the_attempt_blocks (phase : Phase) (current received : Bool)
    (said : note phase current received = .paused ∨ note phase current received = .unread) :
    blocks phase current received false = true := by
  revert said; cases phase <;> cases current <;> cases received <;> decide

def Phase.label : Phase → String
  | .pending => "Delivery pending" | .uncertain => "Delivery uncertain"
  | .submitted => "Notification accepted" | .received => "Received by session"
  | .stale => "Stale route" | .retryable => "Retry authorized"

def Note.name : Note → String
  | .paused => "Paused" | .unread => "Unread" | .read => "Read"
  | .acknowledged => "Acknowledged" | .none => "None"

def Phase.name : Phase → String
  | .pending => "Pending" | .uncertain => "Uncertain" | .submitted => "Submitted"
  | .received => "Received" | .stale => "Stale" | .retryable => "Retryable"
def Action.name : Action → String
  | .begin => "Begin" | .submit => "Submit" | .receive => "Receive"
  | .invalidate => "Invalidate" | .retry => "Retry"
def Guard.name : Guard → String
  | .identity => "identity" | .routed => "routed" | .resolver => "resolver"
  | .notSubmitted => "not_submitted"
  | .quiescent => "quiescent"

def combinations : List (Phase × Action × Bool × Bool × Bool × Bool × Bool) :=
  phases.flatMap fun p => actions.flatMap fun a => [false,true].flatMap fun i =>
  [false,true].flatMap fun r => [false,true].flatMap fun o => [false,true].flatMap fun e =>
  [false,true].map fun q => (p,a,i,r,o,e,q)

def facts (i r o e q : Bool) : Guard → Bool
  | .identity => i | .routed => r | .resolver => o | .notSubmitted => e
  | .quiescent => q

def readable : String :=
  "A new native attempt requires the intended authenticated identity, current routing, an observed idle provider and a due conversation. A conversation with a hold is due once its oldest unread input has waited that long or a non-automated author has written unread input; without a hold it is always due. Busy, question and unavailable observations leave input pending without claiming it. Before external I/O its state is uncertain. A claim replay never grants another submission. Submitted and uncertain attempts do not begin again. Only the intended session records receipt after reading; stale routing acknowledges no messages. A deliberate retry of an uncertain attempt requires current routing, manage authority, and separate recorded assertions of non-submission and permanent quiescence of the old sender and in-flight effect. These assertions are not proved by their input format. Provider acceptance, receiver receipt, work completion and knowledge incorporation are distinct.\n"

def rustEnum (name : String) (variants : List String) : String :=
  "#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]\n" ++
  "#[serde(rename_all = \"snake_case\")]\npub enum " ++ name ++ " {\n" ++
  String.join (variants.map fun v => "    " ++ v ++ ",\n") ++ "}\n\n"

def rustSource : String :=
  "// Generated from journal/spec/Delivery.lean.\n" ++
  "pub const RULES: &str = " ++ (Lean.Json.str readable).compress ++ ";\n\n" ++
  rustEnum "Availability" (availabilities.map Availability.name) ++
  "pub fn can_start(availability: Availability) -> bool {\n    match availability {\n" ++
  String.join (availabilities.map fun a => s!"        Availability::{a.name} => {canStart a},\n") ++
  "    }\n}\n\n" ++
  "/// Whether a conversation's unread input may be claimed: a non-automated author wrote some of it,\n/// or its oldest message has waited at least the conversation's hold.\npub fn due(hold_seconds: u64, age_seconds: u64, direct: bool) -> bool {\n    direct || hold_seconds <= age_seconds\n}\n\n" ++
  rustEnum "Phase" (phases.map Phase.name) ++ rustEnum "Action" (actions.map Action.name) ++
  "#[derive(Default)]\npub struct Facts {\n" ++
  String.join (guards.map fun g => "    pub " ++ g.name ++ ": bool,\n") ++ "}\n\n" ++
  "#[rustfmt::skip]\npub fn blocks(phase: Phase, current: bool, received: bool, conflict: bool) -> bool {\n    match (phase, current, received, conflict) {\n" ++
  String.join (phases.flatMap fun p => [false,true].flatMap fun c => [false,true].flatMap fun r => [false,true].map fun x =>
    s!"        (Phase::{p.name}, {c}, {r}, {x}) => {blocks p c r x},\n") ++ "    }\n}\n\n" ++
  "/// The words an attempt is shown with: one left unresolved on a replaced route reads as stale.\n#[rustfmt::skip]\npub fn label(phase: Phase, current: bool) -> &'static str {\n    match (phase, current) {\n" ++
  String.join (phases.flatMap fun p => [false,true].map fun c =>
    s!"        (Phase::{p.name}, {c}) => " ++ (Lean.Json.str (shown p c).label).compress ++ ",\n") ++ "    }\n}\n\n" ++
  rustEnum "Note" (notes.map Note.name) ++
  "/// What an attempt's reader is told beside its phase.\n#[rustfmt::skip]\npub fn note(phase: Phase, current: bool, received: bool) -> Note {\n    match (phase, current, received) {\n" ++
  String.join (phases.flatMap fun p => [false,true].flatMap fun c => [false,true].map fun r =>
    s!"        (Phase::{p.name}, {c}, {r}) => Note::{(note p c r).name},\n") ++ "    }\n}\n\n" ++
  "#[rustfmt::skip]\npub fn step(phase: Phase, action: Action, facts: Facts) -> Option<Phase> {\n" ++
  "    match (phase, action, facts.identity, facts.routed, facts.resolver, facts.not_submitted, facts.quiescent) {\n" ++
  String.join (combinations.filterMap fun (p,a,i,r,o,e,q) =>
    match step p a (facts i r o e q) with
    | none => none
    | some next => some s!"        (Phase::{p.name}, Action::{a.name}, {i}, {r}, {o}, {e}, {q}) => Some(Phase::{next.name}),\n") ++
  "        _ => None,\n    }\n}\n"

def tlaBool (value : Bool) := if value then "TRUE" else "FALSE"
def tlaSource : String :=
  "---- MODULE DeliveryRules ----\n" ++
  "Step(phase, action, identity, routed, resolver, notSubmitted, quiescent) == CASE\n" ++
  String.intercalate "\n  [] " (combinations.filterMap fun (p,a,i,r,o,e,q) =>
    match step p a (facts i r o e q) with
    | none => none
    | some next => some (
      "    phase = \"" ++ p.name.toLower ++ "\" /\\ action = \"" ++ a.name.toLower ++
      "\" /\\ identity = " ++ tlaBool i ++ " /\\ routed = " ++ tlaBool r ++
      " /\\ resolver = " ++ tlaBool o ++ " /\\ notSubmitted = " ++ tlaBool e ++
      " /\\ quiescent = " ++ tlaBool q ++
      " -> \"" ++ next.name.toLower ++ "\"")) ++ "\n  [] OTHER -> \"rejected\"\n====\n"

end AcDelivery
