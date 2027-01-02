import Emit

namespace AcWorkspace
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
      (answered = false ∧ withdrawn = false ∧ superseded = false ∧ current = true ∧ mine = true) := by grind [AcWorkspace.asking]

/-- A question the viewer must decide: open, current and asked of the viewer, in a conversation
whose work, if it has any, was not cancelled. -/
def decides (state : Asking) (work : Option Phase) : Bool := state == .yours && !(work == some .cancelled)

theorem a_question_is_a_decision_exactly_when_it_is_the_viewers_and_its_work_stands
    (answered withdrawn superseded current mine : Bool) (work : Option Phase) :
    decides (asking answered withdrawn superseded current mine) work = true ↔
      answered = false ∧ withdrawn = false ∧ superseded = false ∧ current = true ∧ mine = true ∧
        work ≠ some .cancelled := by grind [AcWorkspace.asking, AcWorkspace.decides]

theorem a_question_on_cancelled_work_is_not_a_decision (state : Asking) :
    decides state (some .cancelled) = false := by simp [decides]

/-- A question nobody has settled: still awaiting a response or a new proposal. -/
def unsettled : Asking → Bool
  | .answered | .withdrawn | .superseded => false
  | _ => true

/-- An explicit link can cross retro periods. Older stores also have unlinked questions. -/
def successor (answered withdrawn : Bool) (linked later : Option String) : Option String :=
  if withdrawn then none
  else if linked.isSome then linked
  else if answered then none
  else later

def canWithdraw (sameThread : Bool) (state : Asking) : Bool :=
  sameThread && unsettled state

inductive Replacement where
  | refuse | reuse | replace | fresh
  deriving Repr, DecidableEq

/-- A correction can still cite the last answered question when no other ask intervened. -/
def replacement (explicit matchesLast sameContent : Bool) (state : Asking) : Replacement :=
  if explicit then
    if matchesLast && (unsettled state || state == .answered) then .replace else .refuse
  else if !unsettled state then .fresh
  else if state == .waiting || state == .yours then if sameContent then .reuse else .refuse
  else .replace

/-- Reusing a live question is distinct from replaying a stored request key. -/
theorem reuse_exactly_when_still_asked (explicit matchesLast same : Bool) (s : Asking) :
    replacement explicit matchesLast same s = .reuse ↔
      explicit = false ∧ same = true ∧ (s = .waiting ∨ s = .yours) := by grind [AcWorkspace.replacement, AcWorkspace.unsettled]

theorem an_open_question_is_replaced_only_by_name (explicit matchesLast same : Bool) (s : Asking)
    (asked : s = .waiting ∨ s = .yours) :
    replacement explicit matchesLast same s = .replace ↔ explicit = true ∧ matchesLast = true := by
  rcases asked with rfl | rfl <;> cases explicit <;> cases matchesLast <;> cases same <;> decide

theorem settled_opens_fresh (matchesLast same : Bool) (s : Asking) :
    replacement false matchesLast same s = .fresh ↔
      s = .answered ∨ s = .withdrawn ∨ s = .superseded := by grind [AcWorkspace.replacement, AcWorkspace.unsettled]

theorem explicit_correction_ignores_content (matchesLast same : Bool) (s : Asking) :
    replacement true matchesLast same s =
      if matchesLast ∧ s ≠ .withdrawn ∧ s ≠ .superseded then .replace else .refuse := by grind [AcWorkspace.replacement, AcWorkspace.unsettled]

def reviewAnswers (main standIn commander : Bool) (state : Asking) (work : Option Phase) : Bool :=
  (main || standIn) && commander && state == .waiting && !(work == some .cancelled)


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
      state ≠ .answered ∧ state ≠ .withdrawn ∧ state ≠ .superseded ∧ (target = some task ∨ task ∈ affects) := by grind [AcWorkspace.undecided, AcWorkspace.unsettled]

/-- Only a question for the commander may replace one asked of the commander, open or answered,
so another actor cannot clear a pending or held decision by asking again. -/
def displacesCommander (replaces lastCommander nextCommander : Bool) : Bool :=
  replaces && lastCommander && !nextCommander

theorem only_a_commander_question_replaces_a_commander_question (replaces next : Bool)
    (h : displacesCommander replaces true next = false) : replaces = false ∨ next = true := by grind [AcWorkspace.displacesCommander]

end AcWorkspace
