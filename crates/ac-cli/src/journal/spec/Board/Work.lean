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
another unsettled question comes before them; reported work awaits its judge. Ready work stays
ready in the journal, but a new start refuses it while an earlier start still holds it in the slot
or peer ledgers (`resume::already_held`), or when those ledgers were not read, so it is not
offered for pickup. -/
def workLabel (yours asked held unread : Bool) (phase : Phase) : String :=
  if yours then "Your decision"
  else (if asked then "Undecided · " else "") ++
    (if phase == .reported then "Awaiting judgement"
     else if phase == .ready && unread then "Start holdings unread"
     else if phase == .ready && held then "Held by an earlier start"
     else phaseLabel phase)

theorem only_free_ready_work_reads_as_ready_for_pickup (held unread : Bool) :
    workLabel false false held unread .ready = "Ready for pickup" ↔ held = false ∧ unread = false := by
  cases held <;> cases unread <;> decide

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

/-- Where one row about a task (the task itself, its wait or a decision on it) stands on a product of
the company board: the product the work runs in lists it, as its own when the goal is that
product's too and as linked work when the goal belongs to another product; every other product
leaves it out. A goal is counted only by its own product. -/
inductive Place where
  | own | linked | none
  deriving Repr, DecidableEq

def place (ranHere goalHere : Bool) : Place :=
  if !ranHere then .none else if goalHere then .own else .linked

def Place.name : Place → String
  | .own => "own" | .linked => "linked" | .none => "none"

/-- A product of the board, by its name: whether a task's work and its goal belong to it. -/
def placeIn (product ran goal : String) : Place := place (product == ran) (product == goal)

theorem a_row_is_placed_on_exactly_the_product_its_work_runs_in (products : List String)
    (ran goal : String) (distinct : products.Nodup) (known : ran ∈ products) :
    (products.filter (fun p => placeIn p ran goal != .none)).length = 1 := by
  have same : (fun p => placeIn p ran goal != .none) = (fun p => p == ran) := by
    funext p; unfold placeIn place
    cases h : p == ran <;> cases g : p == goal <;> rfl
  rw [same, ← List.countP_eq_length_filter, ← List.count_eq_countP]
  exact distinct.count_of_mem known

theorem linked_work_is_never_its_products_goal (product ran goal : String) :
    placeIn product ran goal = .linked → (product == goal) = false := by
  unfold placeIn place; cases product == ran <;> cases product == goal <;> simp

theorem work_run_in_the_goals_own_product_is_never_linked (product goal : String) :
    placeIn product goal goal ≠ .linked := by
  unfold placeIn place; cases h : product == goal <;> simp

/-- A product already counts the viewer once for each conversation that needs them.
A waiting row can still name another person on that conversation. -/
def additionalWait (viewer countedThread : Bool) : Bool := !(viewer && countedThread)

theorem only_a_wait_for_the_same_person_and_conversation_is_already_counted (viewer countedThread : Bool) :
    additionalWait viewer countedThread = false ↔ viewer = true ∧ countedThread = true := by
  cases viewer <;> cases countedThread <;> decide

/-- How a product is drawn on the company board: a whole card while one of its own goals is still
in the goal overview, work runs in it that is neither accepted nor cancelled, or a decision or a
wait is placed on it; otherwise one line with its name and state. -/
inductive ProductRow where
  | card | line
  deriving Repr, DecidableEq

def productRow (goal working waiting : Bool) : ProductRow :=
  if goal || working || waiting then .card else .line

theorem a_product_is_one_line_exactly_when_nothing_is_open_running_or_waiting (goal working waiting : Bool) :
    productRow goal working waiting = .line ↔ goal = false ∧ working = false ∧ waiting = false := by
  cases goal <;> cases working <;> cases waiting <;> decide

theorem a_decision_or_wait_never_folds_its_product_to_one_line (goal working : Bool) :
    productRow goal working true = .card := by
  cases goal <;> cases working <;> decide

/-- Which assessment dates a task's acceptance on a product: one that accepts the report the task
stands on, while the task is accepted. An older acceptance of reopened work, a rejection or an
acceptance left on cancelled work dates nothing, and nothing else is given a date. -/
def datesAcceptance (accepted accepts current : Bool) : Bool := accepted && accepts && current

theorem only_the_acceptance_of_the_current_report_of_accepted_work_dates_it (accepted accepts current : Bool) :
    datesAcceptance accepted accepts current = true ↔ accepted = true ∧ accepts = true ∧ current = true := by
  cases accepted <;> cases accepts <;> cases current <;> decide

/-- How a product orders its accepted work: dated before undated, and dated work newer first; it shows
the first `latestShown` and `moreShown` more each time more is asked for. -/
def acceptedRank (dated : Bool) : Nat := if dated then 0 else 1
def latestShown : Nat := 3
def moreShown : Nat := 20

theorem dated_acceptances_come_before_undated_ones : acceptedRank true < acceptedRank false := by decide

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
  "export function settled(closed: boolean, undecided: boolean): boolean {\n  return settles[closed ? 1 : 0][undecided ? 1 : 0];\n}\n" ++
  "/** Where a row about a task stands on a product, by [the work runs there][its goal belongs there]. */\n" ++
  "const places = [[" ++ (place false false).name.quote ++ ", " ++ (place false true).name.quote ++ "], [" ++
    (place true false).name.quote ++ ", " ++ (place true true).name.quote ++ "]] as const;\n" ++
  "export type Place = typeof places[number][number];\n" ++
  "export function placeIn(product: string, ran: string, goal: string): Place {\n  return places[product === ran ? 1 : 0][product === goal ? 1 : 0];\n}\n" ++
  "const additional = [[" ++ toString (additionalWait false false) ++ ", " ++ toString (additionalWait false true) ++ "], [" ++
    toString (additionalWait true false) ++ ", " ++ toString (additionalWait true true) ++ "]] as const;\n" ++
  "export function additionalWait(viewer: boolean, countedThread: boolean): boolean {\n  return additional[viewer ? 1 : 0][countedThread ? 1 : 0];\n}\n" ++
  "/** Whether a product is one line, by [own goal in the overview][work running][decision or wait]. */\n" ++
  "const lines = [" ++ String.intercalate ", " ([false, true].map fun g => "[" ++ String.intercalate ", " ([false, true].map fun w =>
    "[" ++ String.intercalate ", " ([false, true].map fun q => toString (productRow g w q == .line)) ++ "]") ++ "]") ++ "] as const;\n" ++
  "export function productLine(goal: boolean, working: boolean, waiting: boolean): boolean {\n  return lines[goal ? 1 : 0][working ? 1 : 0][waiting ? 1 : 0];\n}\n" ++
  "/** Whether an assessment dates a task's acceptance, by [task accepted][assessment accepts][about the report the task stands on]. */\n" ++
  "const dates = [" ++ String.intercalate ", " ([false, true].map fun a => "[" ++ String.intercalate ", " ([false, true].map fun v =>
    "[" ++ String.intercalate ", " ([false, true].map fun c => toString (datesAcceptance a v c)) ++ "]") ++ "]") ++ "] as const;\n" ++
  "export function datesAcceptance(accepted: boolean, accepts: boolean, current: boolean): boolean {\n  return dates[accepted ? 1 : 0][accepts ? 1 : 0][current ? 1 : 0];\n}\n" ++
  "/** Accepted work is ordered by this rank first, dated before undated, then newer first. */\n" ++
  "export const acceptedRanks = [" ++ toString (acceptedRank false) ++ ", " ++ toString (acceptedRank true) ++ "] as const;\n" ++
  "export const latestShown = " ++ toString latestShown ++ ";\nexport const moreShown = " ++ toString moreShown ++ ";\n"

end AcBoard
