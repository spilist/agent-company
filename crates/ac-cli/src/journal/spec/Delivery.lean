import Lean
import Translate

namespace AcDelivery

inductive Availability where
  | idle | busy | question | unavailable
  deriving Repr, DecidableEq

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

inductive Phase where
  | pending | uncertain | submitted | received | stale
  deriving Repr, DecidableEq

inductive Action where
  | begin | submit | receive | invalidate
  deriving Repr, DecidableEq

inductive Guard where
  | identity | routed
  deriving Repr, DecidableEq

def phases : List Phase := [.pending, .uncertain, .submitted, .received, .stale]
def actions : List Action := [.begin, .submit, .receive, .invalidate]
def guards : List Guard := [.identity, .routed]

def blocks (phase : Phase) (current received : Bool) : Bool :=
  current && !received && (phase == .uncertain || phase == .submitted)

theorem uncertain_input_blocks_another_batch : blocks .uncertain true false = true := by rfl
theorem submitted_input_blocks_another_batch : blocks .submitted true false = true := by rfl
theorem separate_receipts_allow_new_input (phase : Phase) : blocks phase true true = false := by
  simp [blocks]
theorem a_replaced_route_allows_new_input (phase : Phase) (received : Bool) :
    blocks phase false received = false := by simp [blocks]

def step (phase : Phase) (action : Action) (facts : Guard → Bool) : Option Phase :=
  match phase, action with
  | .pending, .begin => if facts .identity && facts .routed then some .uncertain else none
  | .uncertain, .submit => if facts .identity then some .submitted else none
  | .received, .submit => if facts .identity then some .received else none
  | .stale, .submit => if facts .identity then some .stale else none
  | .uncertain, .receive | .submitted, .receive =>
    if facts .identity then some (if facts .routed then .received else .stale) else none
  | .pending, .invalidate | .uncertain, .invalidate | .submitted, .invalidate =>
    if !facts .routed then some .stale else none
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
  deriving Repr, DecidableEq

def note (phase : Phase) (current received : Bool) : Note :=
  if current && phase == .uncertain && !received then .paused
  else if current && phase == .submitted && !received then .unread
  else if phase == .received then .read
  else if received then .acknowledged
  else .none

theorem resend_is_said_to_pause_only_where_the_attempt_blocks (phase : Phase) (current received : Bool)
    (said : note phase current received = .paused ∨ note phase current received = .unread) :
    blocks phase current received = true := by
  revert said; cases phase <;> cases current <;> cases received <;> decide

def Phase.label : Phase → String
  | .pending => "Delivery pending" | .uncertain => "Delivery uncertain"
  | .submitted => "Notification accepted" | .received => "Received by session"
  | .stale => "Stale route"

def Phase.name : Phase → String
  | .pending => "Pending" | .uncertain => "Uncertain" | .submitted => "Submitted"
  | .received => "Received" | .stale => "Stale"
def Action.name : Action → String
  | .begin => "Begin" | .submit => "Submit" | .receive => "Receive"
  | .invalidate => "Invalidate"
def Guard.name : Guard → String
  | .identity => "identity" | .routed => "routed"

def combinations : List (Phase × Action × Bool × Bool) :=
  phases.flatMap fun p => actions.flatMap fun a => [false,true].flatMap fun i =>
  [false,true].map fun r => (p,a,i,r)

def facts (i r : Bool) : Guard → Bool
  | .identity => i | .routed => r

def readable : String :=
  "A new attempt requires the intended authenticated identity, current routing, an observed idle provider and a due conversation. A conversation with a hold is due once its oldest unread input has waited that long or a non-automated author has written unread input; without a hold it is always due. Busy, question and unavailable observations leave input pending without claiming it. Before external I/O its state is uncertain. A claim replay never grants another submission. Submitted and uncertain attempts do not begin again. Only the intended session records receipt after reading; stale routing acknowledges no messages. An unresolved attempt is never sent again; reassignment or a separate acknowledgement of its messages lets later input leave. Provider acceptance, receiver receipt, work completion and knowledge incorporation are distinct.\n"

/-- The words an attempt is shown with: one left unresolved on a replaced route reads as stale. -/
def label (phase : Phase) (current : Bool) : String := (shown phase current).label

theorem input_is_due_exactly_when_direct_or_held_long_enough (hold age : Nat) (direct : Bool) :
    due hold age direct = true ↔ direct = true ∨ hold ≤ age := by simp [due]

theorem an_attempt_blocks_exactly_on_the_current_route_with_an_unreceived_open_phase
    (phase : Phase) (current received : Bool) :
    blocks phase current received = true ↔
      current = true ∧ received = false ∧ (phase = .uncertain ∨ phase = .submitted) := by
  cases phase <;> cases current <;> cases received <;> decide

rust_module rules where
  emit_type Availability "#[derive(serde::Serialize, serde::Deserialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_fn canStart
  emit_fn due
  emit_type Phase "#[derive(serde::Serialize, serde::Deserialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_type Action "#[derive(serde::Serialize, serde::Deserialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_type Guard "#[allow(dead_code)]"
  emit_facts Guard
  emit_fn blocks
  emit_fn shown
  emit_fn Phase.label
  emit_fn label
  emit_type Note "#[derive(serde::Serialize, serde::Deserialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_fn note
  emit_fn step

def rustSource : String :=
  "// Generated from journal/spec/Delivery.lean.\n" ++
  "pub const RULES: &str = " ++ (Lean.Json.str readable).compress ++ ";\n\n" ++ rules.rust

def tlaBool (value : Bool) := if value then "TRUE" else "FALSE"
def tlaSource : String :=
  "---- MODULE DeliveryRules ----\n" ++
  "Step(phase, action, identity, routed) == CASE\n" ++
  String.intercalate "\n  [] " (combinations.filterMap fun (p,a,i,r) =>
    match step p a (facts i r) with
    | none => none
    | some next => some (
      "    phase = \"" ++ p.name.toLower ++ "\" /\\ action = \"" ++ a.name.toLower ++
      "\" /\\ identity = " ++ tlaBool i ++ " /\\ routed = " ++ tlaBool r ++
      " -> \"" ++ next.name.toLower ++ "\"")) ++ "\n  [] OTHER -> \"rejected\"\n====\n"

end AcDelivery
