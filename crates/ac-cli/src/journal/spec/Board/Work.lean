import Emit

namespace AcBoard
open AcJournal (Phase)

/-- The person who can move work on the first screen. A pending decision
already has a row of its own. -/
inductive WaitRole where
  | judge | session | omitRow
  deriving Repr, DecidableEq

def waitRole (closed decided : Bool) (phase : Phase) : WaitRole :=
  if closed || decided then .omitRow
  else match phase with
    | .reported => .judge
    | .waiting => .session
    | _ => .omitRow

theorem first_screen_names_exactly_the_pending_actor (closed decided : Bool) (phase : Phase) :
    (waitRole closed decided phase = .judge ↔ closed = false ∧ decided = false ∧ phase = .reported) ∧
    (waitRole closed decided phase = .session ↔ closed = false ∧ decided = false ∧ phase = .waiting) := by
  cases closed <;> cases decided <;> cases phase <;> decide

/-- Who one stretch of a task's wait is on, read from records alone: an open question names
its respondent, the commander first; once an answer arrived or the task was made ready again, the
next start belongs to main or to automatic resume; with no such record nobody is named. -/
inductive WaitHolder where
  | commander | main | released | unattributed
  deriving Repr, DecidableEq

def waitHolder (commanderAsked mainAsked released : Bool) : WaitHolder :=
  if commanderAsked then .commander
  else if mainAsked then .main
  else if released then .released
  else .unattributed

theorem main_holds_a_wait_only_while_its_question_is_open (c m r : Bool) :
    waitHolder c m r = .main ↔ c = false ∧ m = true := by
  cases c <;> cases m <;> cases r <;> decide

/-- What a receipt's phase does to a wait in progress: it keeps waiting, releases the wait for
the next start, continues the work (a worker started or reported), or ends the task. -/
inductive WaitEnd where
  | waiting | released | resumed | ended
  deriving Repr, DecidableEq

def waitEnd : Phase → WaitEnd
  | .waiting => .waiting | .ready => .released
  | .running | .reported => .resumed | .accepted | .cancelled => .ended

def phaseLabel : Phase → String
  | .ready => "Ready for pickup" | .running => "In progress" | .waiting => "Waiting on a condition"
  | .reported => "Needs consumer assessment" | .accepted => "Complete" | .cancelled => "Cancelled"

/-- The words a goal's work is listed with. A question the viewer must answer replaces them, and
another unsettled question comes before them; reported work awaits its judge. -/
def workLabel (yours asked : Bool) (phase : Phase) : String :=
  if yours then "Your decision"
  else (if asked then "Undecided · " else "") ++
    (if phase == .reported then "Awaiting judgement" else phaseLabel phase)

/-- Offered to an idle worker with a free slot exactly when ready, untaken, unheld, no predecessor. -/
def offerable (idle free ready taken held predecessor : Bool) : Bool :=
  idle && free && ready && !taken && !held && !predecessor
theorem an_offer_needs_all_six (idle free ready taken held predecessor : Bool) :
    offerable idle free ready taken held predecessor = true ↔
      idle = true ∧ free = true ∧ ready = true ∧ taken = false ∧ held = false ∧ predecessor = false := by
  cases idle <;> cases free <;> cases ready <;> cases taken <;> cases held <;> cases predecessor <;> decide
/-- Idle seconds since the latest finished or waiting report; never negative. -/
def idleSeconds (reportAt now : Nat) : Nat := now - reportAt
theorem idle_seconds_never_exceeds_now (reportAt now : Nat) : idleSeconds reportAt now ≤ now := by
  unfold idleSeconds; exact Nat.sub_le now reportAt

end AcBoard
