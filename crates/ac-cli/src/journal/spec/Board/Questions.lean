import Emit

namespace AcBoard
open AcJournal (Phase)

/-- How a question reads to the one looking at it. -/
inductive Asking where
  | answered | withdrawn | superseded | mending | stale | waiting | yours
  deriving Repr, DecidableEq

def asking (answered withdrawn superseded current mending mine : Bool) : Asking :=
  if answered then .answered
  else if withdrawn then .withdrawn
  else if superseded then .superseded
  else if mending then .mending
  else if !current then .stale
  else if !mine then .waiting
  else .yours

theorem only_the_respondent_of_a_current_open_question_is_asked
    (answered withdrawn superseded current mending mine : Bool) :
    asking answered withdrawn superseded current mending mine = .yours ↔
      (answered = false ∧ withdrawn = false ∧ superseded = false ∧ mending = false ∧ current = true ∧ mine = true) := by
  cases answered <;> cases withdrawn <;> cases superseded <;> cases current <;> cases mending <;> cases mine <;> decide

theorem a_closed_question_never_reads_as_mending
    (answered withdrawn superseded current mending mine : Bool) (done : answered = true ∨ withdrawn = true ∨ superseded = true) :
    asking answered withdrawn superseded current mending mine = .mending ↔
      answered = false ∧ withdrawn = false ∧ superseded = false ∧ mending = true := by
  cases answered <;> cases withdrawn <;> cases superseded <;> cases current <;> cases mending <;> cases mine <;>
    simp [asking] at done ⊢ <;> try decide

/-- A question the viewer must decide: open, current and asked of the viewer, in a conversation
whose work, if it has any, was not cancelled. -/
def decides (state : Asking) (work : Option Phase) : Bool := state == .yours && !(work == some .cancelled)

theorem a_question_is_a_decision_exactly_when_it_is_the_viewers_and_its_work_stands
    (answered withdrawn superseded current mending mine : Bool) (work : Option Phase) :
    decides (asking answered withdrawn superseded current mending mine) work = true ↔
      answered = false ∧ withdrawn = false ∧ superseded = false ∧ mending = false ∧ current = true ∧ mine = true ∧
        work ≠ some .cancelled := by
  cases answered <;> cases withdrawn <;> cases superseded <;> cases current <;> cases mending <;> cases mine <;> cases work <;>
    simp [decides, asking] <;> decide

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
  else if sameContent && (state == .waiting || state == .yours) then .reuse
  else .replace

/-- Reusing a live question is distinct from replaying a stored request key. -/
theorem reuse_exactly_when_still_asked (explicit matchesLast same : Bool) (s : Asking) :
    replacement explicit matchesLast same s = .reuse ↔
      explicit = false ∧ same = true ∧ (s = .waiting ∨ s = .yours) := by
  cases s <;> cases explicit <;> cases matchesLast <;> cases same <;> decide

theorem settled_opens_fresh (matchesLast same : Bool) (s : Asking) :
    replacement false matchesLast same s = .fresh ↔
      s = .answered ∨ s = .withdrawn ∨ s = .superseded := by
  cases s <;> cases matchesLast <;> cases same <;> decide

theorem explicit_correction_ignores_content (matchesLast same : Bool) (s : Asking) :
    replacement true matchesLast same s =
      if matchesLast ∧ s ≠ .withdrawn ∧ s ≠ .superseded then .replace else .refuse := by
  cases s <;> cases matchesLast <;> cases same <;> decide

def reviewAnswers (main commander : Bool) (state : Asking) (work : Option Phase) : Bool :=
  main && commander && state == .waiting && !(work == some .cancelled)

def possibleAnswer (commander comment sameThread later : Bool) : Bool :=
  commander && comment && sameThread && later

theorem withdrawal_settles_the_question (current mending mine : Bool) :
    unsettled (asking false true false current mending mine) = false := by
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
