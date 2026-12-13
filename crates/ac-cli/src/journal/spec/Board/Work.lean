import Emit

namespace AcBoard
open AcJournal (Phase phases)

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

/-- How much of a goal's work its consumer accepted, and how much was cancelled. -/
def met (work : List Phase) : Nat := (work.filter (· == .accepted)).length
def dropped (work : List Phase) : Nat := (work.filter (· == .cancelled)).length

/-- How many of a goal's tasks stand in one place of the overview. -/
def tallied (which : Tally) (work : List Phase) : Nat := (work.filter (tally · == which)).length

theorem the_overview_counts_accepted_and_cancelled_as_met_and_dropped (work : List Phase) :
    tallied .accepted work = met work ∧ tallied .cancelled work = dropped work := by
  induction work with
  | nil => simp [tallied, met, dropped]
  | cons head tail step => cases head <;> simp_all +decide [tallied, met, dropped, tally]

theorem the_four_overview_counts_cover_each_task_once (work : List Phase) :
    tallied .accepted work + tallied .awaiting work + tallied .remaining work
      + tallied .cancelled work = work.length := by
  induction work with
  | nil => simp [tallied]
  | cons head tail step => cases head <;> simp +decide [tallied, tally] at step ⊢ <;> omega

/-- A goal leaves the goal overview only when it is closed and none of its work is undecided: a
question settles apart from the phase, so a closed goal with undecided work still awaits a decision. -/
def settled (closed asked : Bool) : Bool := closed && !asked

theorem a_goal_with_undecided_work_is_never_settled (closed : Bool) : settled closed true = false := by
  cases closed <;> decide

theorem a_goal_is_settled_exactly_when_closed_with_nothing_undecided (closed asked : Bool) :
    settled closed asked = true ↔ closed = true ∧ asked = false := by
  cases closed <;> cases asked <;> decide

/-- The page reads each task's place in the goal overview from this table, keyed by the phase the
state already carries, so nothing new is sent and the page holds no copy of the rule. -/
def tsSource : String :=
  "// Generated from journal/spec/Board/Work.lean.\n" ++
  "/** Where a task stands in the goal overview, by its phase; reported and cancelled work is never accepted. */\n" ++
  "export const tallies = { " ++ String.intercalate ", " (phases.map fun p => (Phase.name p).toLower ++ ": '" ++ (tally p).name ++ "'") ++ " } as const;\n" ++
  "export type Tally = typeof tallies[keyof typeof tallies];\n" ++
  "export function tallyOf(phase: string): Tally | undefined {\n  return (tallies as Record<string, Tally>)[phase];\n}\n" ++
  "/** Whether a goal has left the goal overview, by [closed][undecided]: a closed goal with undecided work has not. */\n" ++
  "const settles = [[" ++ toString (settled false false) ++ ", " ++ toString (settled false true) ++ "], [" ++
    toString (settled true false) ++ ", " ++ toString (settled true true) ++ "]] as const;\n" ++
  "export function settled(closed: boolean, undecided: boolean): boolean {\n  return settles[closed ? 1 : 0][undecided ? 1 : 0];\n}\n"

end AcBoard
