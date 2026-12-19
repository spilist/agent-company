import Emit

namespace AcBoard
open AcJournal (Phase)

/-- How a question reads to the one looking at it. -/
inductive Asking where
  | answered | withdrawn | superseded | stale | waiting | yours
  deriving Repr, DecidableEq

def asking (answered withdrawn superseded current mine : Bool) : Asking :=
  if answered then .answered
  else if withdrawn then .withdrawn
  else if superseded then .superseded
  else if !current then .stale
  else if !mine then .waiting
  else .yours

theorem only_the_respondent_of_a_current_open_question_is_asked
    (answered withdrawn superseded current mine : Bool) :
    asking answered withdrawn superseded current mine = .yours ↔
      (answered = false ∧ withdrawn = false ∧ superseded = false ∧ current = true ∧ mine = true) := by
  cases answered <;> cases withdrawn <;> cases superseded <;> cases current <;> cases mine <;> decide

/-- A question the viewer must decide: open, current and asked of the viewer, in a conversation
whose work, if it has any, was not cancelled. -/
def decides (state : Asking) (work : Option Phase) : Bool := state == .yours && !(work == some .cancelled)

theorem a_question_is_a_decision_exactly_when_it_is_the_viewers_and_its_work_stands
    (answered withdrawn superseded current mine : Bool) (work : Option Phase) :
    decides (asking answered withdrawn superseded current mine) work = true ↔
      answered = false ∧ withdrawn = false ∧ superseded = false ∧ current = true ∧ mine = true ∧
        work ≠ some .cancelled := by
  cases answered <;> cases withdrawn <;> cases superseded <;> cases current <;> cases mine <;> cases work <;>
    simp [decides, asking] <;> decide

theorem a_question_on_cancelled_work_is_not_a_decision (state : Asking) :
    decides state (some .cancelled) = false := by simp [decides]

/-- A question nobody has settled: still awaiting a response or a new proposal. -/
def unsettled : Asking → Bool
  | .answered | .withdrawn | .superseded => false
  | _ => true

/-- Only an explicit link, a withdrawal or an answer settles a question; a later question in the
same conversation never does, because a conversation may hold several independent decisions. -/
def successor (withdrawn : Bool) (linked : Option String) : Option String :=
  if withdrawn then none else linked

theorem a_later_question_alone_never_supersedes (withdrawn : Bool) :
    successor withdrawn none = none := by
  cases withdrawn <;> rfl

def canWithdraw (sameThread : Bool) (state : Asking) : Bool :=
  sameThread && unsettled state

inductive Replacement where
  | refuse | reuse | replace | fresh
  deriving Repr, DecidableEq

/-- A correction can name any unsettled question of the conversation, or the last answered one when
no other ask intervened. -/
def correctable (isLast : Bool) (state : Asking) : Bool :=
  unsettled state || (isLast && state == .answered)

/-- `explicit` is a named correction and `eligible` says whether its target is correctable.
Otherwise `twin` is the state of the newest question with the same text, and `same` says whether
everything else is equal too. An unsettled twin that is still asked and unchanged is reused, a
changed or stale one is replaced, and any other question opens beside what is already open. -/
def replacement (explicit eligible same : Bool) (twin : Option Asking) : Replacement :=
  if explicit then
    if eligible then .replace else .refuse
  else match twin with
    | none => .fresh
    | some s =>
      if !unsettled s then .fresh
      else if same && (s == .waiting || s == .yours) then .reuse
      else .replace

/-- Reusing a live question is distinct from replaying a stored request key. -/
theorem reuse_exactly_when_still_asked (eligible same : Bool) (twin : Option Asking) :
    replacement false eligible same twin = .reuse ↔
      same = true ∧ (twin = some .waiting ∨ twin = some .yours) := by
  cases eligible <;> cases same <;> rcases twin with _ | s <;> try (cases s <;> simp [replacement, unsettled])
  all_goals simp [replacement]

/-- A question with other text never replaces an open one without being named. -/
theorem a_different_question_never_replaces_an_open_one (eligible same : Bool) :
    replacement false eligible same none = .fresh := by
  cases eligible <;> cases same <;> rfl

theorem a_settled_twin_opens_fresh (eligible same : Bool) (s : Asking) (h : unsettled s = false) :
    replacement false eligible same (some s) = .fresh := by
  simp [replacement, h]

theorem explicit_correction_ignores_content (eligible same : Bool) (twin : Option Asking) :
    replacement true eligible same twin = if eligible then .replace else .refuse := by
  cases eligible <;> cases same <;> rcases twin with _ | s <;> rfl

theorem correction_reaches_any_open_question (isLast : Bool) (s : Asking) :
    correctable isLast s = true ↔ unsettled s = true ∨ (isLast = true ∧ s = .answered) := by
  cases isLast <;> cases s <;> decide

def reviewAnswers (main commander : Bool) (state : Asking) (work : Option Phase) : Bool :=
  main && commander && state == .waiting && !(work == some .cancelled)

def possibleAnswer (commander comment sameThread later : Bool) : Bool :=
  commander && comment && sameThread && later

theorem withdrawal_settles_the_question (current mine : Bool) :
    unsettled (asking false true false current mine) = false := by
  simp [asking, unsettled]

/-- Whether a question leaves work undecided: it is unsettled, and it was asked in a conversation
about that work or names the work among what it affects. The work's phase plays no part, so a
question on accepted work still shows. -/
def undecided (task : String) (target : Option String) (affects : List String) (state : Asking) : Bool :=
  unsettled state && (target.toList ++ affects).contains task

theorem work_is_undecided_exactly_by_an_unsettled_question_about_it (task : String)
    (target : Option String) (affects : List String) (state : Asking) :
    undecided task target affects state = true ↔
      state ≠ .answered ∧ state ≠ .withdrawn ∧ state ≠ .superseded ∧ (target = some task ∨ task ∈ affects) := by
  cases state <;> cases target <;> simp [undecided, unsettled, @eq_comm _ task]

end AcBoard
