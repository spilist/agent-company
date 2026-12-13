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

def phaseLabel : Phase → String
  | .ready => "Ready for pickup" | .running => "In progress" | .waiting => "Waiting on a condition"
  | .reported => "Needs consumer assessment" | .accepted => "Complete" | .cancelled => "Cancelled"

/-- The words a goal's work is listed with. A question the viewer must answer replaces them, and
another unsettled question comes before them; reported work awaits its judge. -/
def workLabel (yours asked : Bool) (phase : Phase) : String :=
  if yours then "Your decision"
  else (if asked then "Undecided · " else "") ++
    (if phase == .reported then "Awaiting judgement" else phaseLabel phase)

/-- Where one task of a goal stands in the goal overview: accepted by its consumer, reported
and awaiting its judge, cancelled, or still remaining. Reported and cancelled work is never
accepted work. -/
inductive Tally where
  | accepted | awaiting | remaining | cancelled
  deriving Repr, DecidableEq

def tally : Phase → Tally
  | .accepted => .accepted | .reported => .awaiting | .cancelled => .cancelled
  | _ => .remaining

def Tally.name : Tally → String
  | .accepted => "accepted" | .awaiting => "awaiting" | .remaining => "remaining" | .cancelled => "cancelled"

theorem awaiting_is_exactly_the_open_judge_row (phase : Phase) :
    tally phase = .awaiting ↔ waitRole false false phase = .judge := by
  cases phase <;> decide

end AcBoard
