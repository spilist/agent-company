import Emit

namespace AcBoard
open AcJournal (Phase phases)

/-- Work that no longer changes: accepted by its consumer or cancelled. -/
def finished : Phase → Bool
  | .accepted | .cancelled => true
  | _ => false

/-- Terminal phases used by the CLI summary and by its filters on later snapshots. -/
def finishedPhases : List Phase := phases.filter finished

theorem membership_matches_finished (p : Phase) :
    p ∈ finishedPhases ↔ finished p = true := by
  cases p <;> decide

inductive GoalOutcome where
  | achieved | stopped | legacy
  deriving Repr, DecidableEq, BEq

def workFinished (work : List Phase) : Bool := work.all finished
def goalClosed (outcome : Option GoalOutcome) (work : List Phase) : Bool :=
  outcome.isSome && workFinished work
theorem a_goal_closes_exactly_when_an_outcome_is_recorded_and_all_work_is_finished
    (outcome : Option GoalOutcome) (work : List Phase) :
    goalClosed outcome work = true ↔
      outcome.isSome = true ∧ ∀ phase ∈ work, finished phase = true := by
  cases outcome <;> simp [goalClosed, workFinished]
theorem finished_work_without_an_outcome_never_closes (work : List Phase) :
    goalClosed none work = false := by simp [goalClosed]
example : goalClosed none [] = false := by decide
example : goalClosed none [.accepted] = false := by decide
example : goalClosed none [.cancelled] = false := by decide
example : goalClosed none [.accepted, .cancelled] = false := by decide
example : goalClosed (some .stopped) [] = true := by decide
example : goalClosed (some .achieved) [.accepted, .cancelled] = true := by decide
/-- Whether a new goal may open below the open-goal WIP limit: only while the open count is
below the limit. Work under an existing goal is not a new goal and is not gated by this. -/
def wipRoom (openCount maxOpen : Nat) : Bool := openCount < maxOpen
theorem a_goal_opens_exactly_below_the_limit (openCount maxOpen : Nat) :
    wipRoom openCount maxOpen = true ↔ openCount < maxOpen := by simp [wipRoom]

/-- An automatic report keeps its judge. Until installation is recorded,
    its next check is about the queue. An open question takes precedence. -/
def queueStep (asked eligible done publishing ready compared different : Bool) : Option String :=
  if asked || !eligible || done then none
  else if publishing then some "Check publication"
  else if ready then some "Check final verification"
  else if !compared then some "Check queue status"
  else if different then some "Recheck base · differs from installed version"
  else some "Check review and installation decision"

theorem queue_step_exactly_while_pending (a e d p r c b : Bool) :
    (queueStep a e d p r c b).isSome = (!a && e && !d) := by
  cases a <;> cases e <;> cases d <;> cases p <;> cases r <;> cases c <;> cases b <;> decide

theorem decision_check_needs_matching_base (a e d p r c b : Bool)
    (h : queueStep a e d p r c b = some "Check review and installation decision") :
    c = true ∧ b = false := by
  unfold queueStep at h
  repeat' split at h <;> simp_all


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

/-- Whose turn an unfinished task of a goal is on the home's goal pulse. It extends `waitRole`: the
judge once the task is reported, its worker while it waits on a condition or runs, and nobody's
yet while it waits for pickup. A question about the task is drawn only by its own decision card and
the red square, never as a turn, so the pulse does not draw it twice. A closed goal has no turns. -/
inductive Turn where
  | judge | worker | pickup | none
  deriving Repr, DecidableEq

def pulseTurn (closed decided : Bool) (phase : Phase) : Turn :=
  match waitRole closed decided phase with
  | .judge => .judge
  | .session => .worker
  | .omitRow =>
    if closed || decided then .none
    else match phase with
      | .running => .worker
      | .ready => .pickup
      | _ => .none

theorem every_waiting_row_has_the_same_actor_on_the_pulse (closed decided : Bool) (phase : Phase) :
    (waitRole closed decided phase = .judge → pulseTurn closed decided phase = .judge) ∧
    (waitRole closed decided phase = .session → pulseTurn closed decided phase = .worker) := by
  cases closed <;> cases decided <;> cases phase <;> decide

theorem the_pulse_adds_only_running_and_pickup_turns_to_the_waiting_list (closed decided : Bool) (phase : Phase) :
    waitRole closed decided phase = .omitRow → pulseTurn closed decided phase ≠ .none →
      phase = .running ∨ phase = .ready := by
  cases closed <;> cases decided <;> cases phase <;> decide

theorem no_turn_iff (closed decided : Bool) (phase : Phase) :
    pulseTurn closed decided phase = .none ↔
      closed = true ∨ decided = true ∨ phase = .accepted ∨ phase = .cancelled := by
  cases closed <;> cases decided <;> cases phase <;> decide

/-- What happens next on a turn: the judge assesses the report, a waiting worker resumes on the
condition its report names, a running worker works, and someone takes work no one has taken; no
one is pending. -/
inductive Next where
  | hold | queue | assess | resume | work | take | none
  deriving Repr, DecidableEq

def turnNext (held queued : Bool) : Turn → Phase → Next
  | .judge, _ => if held then .hold else if queued then .queue else .assess
  | .worker, .waiting => .resume
  | .worker, _ => .work
  | .pickup, _ => if held then .hold else .take
  | .none, _ => .none

theorem only_unheld_pickup_calls_for_a_take (held queued : Bool) (p : Phase) :
    turnNext held queued .pickup p = .take ↔ held = false := by
  cases held <;> simp [turnNext]

theorem queued_judgement_waits_for_the_queue (p : Phase) : turnNext false true .judge p = .queue := by rfl

theorem a_hold_precedes_queue_and_assessment (q : Bool) (p : Phase) :
    turnNext true q .judge p = .hold := by rfl

def Next.name : Next → String
  | .hold => "hold" | .queue => "queue" | .assess => "assess" | .resume => "resume" | .work => "work" | .take => "take"
  | .none => "none"

/-- The record that dates when a turn began: the latest report for a judge or a wait, the take of
the current sortie for running work, and for work waiting for pickup the later of its latest
revision and its latest rejection (`reopenedAt`), since a rejection returns work to pickup
without a revision. Nothing else dates a turn. -/
inductive Since where
  | report | sortie | reopened | none
  deriving Repr, DecidableEq

def turnSince : Turn → Phase → Since
  | .judge, _ => .report
  | .worker, .waiting => .report
  | .worker, _ => .sortie
  | .pickup, _ => .reopened
  | .none, _ => .none

def Since.name : Since → String
  | .report => "report" | .sortie => "sortie" | .reopened => "reopened" | .none => "none"

theorem every_turn_is_dated_by_a_record (closed decided : Bool) (phase : Phase) :
    turnSince (pulseTurn closed decided phase) phase = .none ↔ pulseTurn closed decided phase = .none := by
  cases closed <;> cases decided <;> cases phase <;> decide

/-- When work went back to pickup, in milliseconds: the later of its latest revision and its latest
rejection; unknown only when neither is recorded. -/
def reopenedAt : Option Nat → Option Nat → Option Nat
  | some revised, some rejected => some (max revised rejected)
  | some revised, none => some revised
  | none, rejected => rejected

theorem a_rejection_after_the_revision_dates_the_return (revised rejected : Nat) (later : revised < rejected) :
    reopenedAt (some revised) (some rejected) = some rejected := by
  simp [reopenedAt]; omega

/-- The order of a goal's turns: dated before undated, older first. -/
def pulseBefore : Option Nat → Option Nat → Bool
  | some a, some b => a < b
  | some _, none => true
  | none, _ => false

theorem an_undated_turn_never_comes_before_another (b : Option Nat) : pulseBefore none b = false := by
  cases b <;> rfl

/-- Who holds a turn: the judge, the session of the task's own conversation for its worker (as on
the waiting list), and the routed session for manual pickup. -/
def turnWho (manual : Bool) (turn : Turn) (judge : String) (session : Option String) : Option String :=
  match turn with
  | .judge => some judge
  | .worker => session
  | .pickup => if manual then session else none
  | .none => none

theorem pickup_follows_route_only_when_manual (manual : Bool) (judge holder : String) :
    turnWho manual .pickup judge (some holder) = some holder ↔ manual = true := by
  cases manual <;> simp [turnWho]

/-- A session that held the main commission and is no longer among the live main sessions: work
whose turn it holds waits on a former lead. -/
def formerMain (held live : Bool) : Bool := held && !live

theorem a_live_main_is_never_former (held : Bool) : formerMain held true = false := by
  cases held <;> decide

/-- A product card repeats neither its waits nor its accepted rows while one of its own open goals
is drawn below it with its pulse; its accepted list then opens on request. -/
def productDetail (ownOpenGoal : Bool) : Bool := !ownOpenGoal

/-- The order of a goal's acceptances, in milliseconds: dated before undated (`acceptedRank`), newer
first. Only complete dates establish recency. -/
def acceptedBefore : Option Nat → Option Nat → Bool
  | some a, some b => b < a
  | some _, none => true
  | none, _ => false

theorem a_dated_acceptance_comes_before_an_undated_one (a : Nat) : acceptedBefore (some a) none = true := rfl

/-- An undated acceptance could be newer than the first dated one. -/
def latestKnown (dated accepted : Nat) : Bool := dated == accepted

theorem missing_date_precludes_latest (dated accepted : Nat) (h : dated < accepted) :
    latestKnown dated accepted = false := by
  simp [latestKnown, Nat.ne_of_lt h]

def pulseShown : Nat := 4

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

/-- The weekly projection and goal closure agree on a terminal receipt. -/
theorem wait_ends_with_the_task (p : Phase) :
    waitEnd p = .ended ↔ finished p = true := by cases p <;> decide

/-- Any number of waiting and pickup receipts leave the first stop unchanged.
Later receipts cannot replace the worker or terminal phase that stopped this wait. -/
theorem first_stop_of_a_wait (before after : List Phase) (stop : Phase)
    (pending : ∀ p ∈ before, p = .waiting ∨ p = .ready)
    (done : stop = .running ∨ stop = .reported ∨ finished stop = true) :
    (before ++ stop :: after).find? (fun p => waitEnd p == .resumed || waitEnd p == .ended) =
      some stop := by
  induction before with
  | nil => cases stop <;> simp_all [finished, waitEnd]
  | cons p ps ih =>
    have tail := ih (fun q h => pending q (by simp [h]))
    rcases pending p (by simp) with rfl | rfl <;> simpa [waitEnd] using tail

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
  "/** Whether a product card draws its waits and accepted rows: not while one of its own open goals is drawn below with its pulse. */\n" ++
  "const detailed = [" ++ toString (productDetail false) ++ ", " ++ toString (productDetail true) ++ "] as const;\n" ++
  "export function productDetail(ownOpenGoal: boolean): boolean {\n  return detailed[ownOpenGoal ? 1 : 0];\n}\n" ++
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
