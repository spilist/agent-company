import Lean

namespace AcSchedule

/-- A due time has arrived once the clock reaches it. -/
def due (now nextDue : Nat) : Bool := nextDue ≤ now

theorem a_due_time_reached_is_due (now nextDue : Nat) (reached : nextDue ≤ now) :
    due now nextDue = true := by simp [due]; omega

theorem a_future_due_is_not_due (now nextDue : Nat) (future : now < nextDue) :
    due now nextDue = false := by simp [due]; omega

/-- A run starts only when its due time arrived and no run for the device is dangling. -/
def shouldStart (isDue dangling : Bool) : Bool := isDue && !dangling

theorem a_due_run_without_a_dangling_run_starts :
    shouldStart true false = true := by rfl

theorem a_dangling_run_blocks_a_second_start (isDue : Bool) :
    shouldStart isDue true = false := by cases isDue <;> rfl

theorem a_undue_run_starts_nothing (dangling : Bool) :
    shouldStart false dangling = false := by cases dangling <;> rfl

/-- A started-but-unfinished run is uncertain. -/
def uncertain (dangling : Bool) : Bool := dangling

theorem a_dangling_run_is_uncertain : uncertain true = true := by rfl

theorem a_finished_run_is_not_uncertain : uncertain false = false := by rfl

def maximumTime : Nat := 18446744073709551615

/-- The next due after a finished run is the finish time plus the stored interval,
stopped at the largest time. -/
def nextDue (finished interval : Nat) : Nat :=
  if finished ≤ maximumTime - interval then finished + interval else maximumTime

theorem next_due_is_snapped_after_finish (finished interval : Nat)
    (within : finished + interval ≤ maximumTime) :
    nextDue finished interval = finished + interval := by
  unfold nextDue
  split
  rename_i h
  · rfl
  · omega

theorem next_due_advances_when_the_interval_is_positive (finished interval : Nat)
    (positive : 0 < interval) (within : finished + interval ≤ maximumTime) :
    finished < nextDue finished interval := by
  unfold nextDue
  split
  rename_i h
  · omega
  · omega

/-- Valid stored intervals, in seconds: at least one second, at most one day. -/
def maximumIntervalSeconds : Nat := 86400

def validIntervalSeconds (seconds : Nat) : Bool :=
  1 ≤ seconds && seconds ≤ maximumIntervalSeconds

theorem an_interval_of_one_second_is_valid :
    validIntervalSeconds 1 = true := by rfl

theorem an_interval_of_one_day_is_valid :
    validIntervalSeconds 86400 = true := by rfl

theorem zero_interval_is_not_valid : validIntervalSeconds 0 = false := by rfl

theorem an_interval_past_a_day_is_not_valid : validIntervalSeconds 86401 = false := by rfl

/-- The key of one run: its device, then its due time. A duplicate record of the same
due names the same key and creates no second run. -/
def runKey (device dueAt : String) : String := device ++ "@" ++ dueAt

/-- The run a tick performs for a due device: start it and leave it dangling, or start
nothing when its due time is future or a run is already dangling. -/
inductive Action where
  | start | wait
  deriving DecidableEq, Repr

def act (isDue dangling : Bool) : Action :=
  if shouldStart isDue dangling then .start else .wait

theorem a_due_run_starts (dangling : Bool) : act true dangling = if dangling then .wait else .start := by
  cases dangling <;> rfl

theorem an_undue_run_waits (dangling : Bool) : act false dangling = .wait := by
  cases dangling <;> rfl

/-- Whether a dangling run is shown as uncertain. -/
def shownAsUncertain (dangling : Bool) : Bool := uncertain dangling

theorem uncertain_is_shown_first : shownAsUncertain true = true := by rfl

/-- The record of one device: whether a run is dangling, how many runs started and
finished, and the current next due. -/
structure Record where
  dangling : Bool
  started : Nat
  finishedCount : Nat
  nextDue : Nat
  deriving DecidableEq, Repr

inductive Event where
  | startRun (isDue : Bool)
  | finishRun (finished interval : Nat)
  | duplicate
  deriving DecidableEq, Repr

def apply (r : Record) : Event → Record
  | .startRun isDue =>
    match act isDue r.dangling with
    | .start => { r with dangling := true, started := r.started + 1 }
    | .wait => r
  | .finishRun finished interval =>
    if r.dangling then
      { r with dangling := false, finishedCount := r.finishedCount + 1, nextDue := nextDue finished interval }
    else r
  | .duplicate => r

def run (r : Record) (events : List Event) : Record := events.foldl apply r

/-- Starts never pass finished plus one dangling run. -/
def within (r : Record) : Prop := r.started ≤ r.finishedCount + (if r.dangling then 1 else 0)

theorem a_step_keeps_starts_within_finished (r : Record) (event : Event)
    (kept : within r) : within (apply r event) := by
  obtain ⟨dangling, started, finishedCount, nextDue⟩ := r
  cases event with
  | startRun isDue =>
    cases isDue <;> cases dangling <;>
      simp_all [apply, act, shouldStart, within] <;> omega
  | finishRun finished interval =>
    cases dangling <;> simp_all [apply, within] <;> omega
  | duplicate => exact kept

theorem starts_stay_within_finished (events : List Event) (r : Record)
    (kept : within r) : within (run r events) := by
  induction events generalizing r with
  | nil => exact kept
  | cons head tail ih => exact ih _ (a_step_keeps_starts_within_finished r head kept)

def period : Nat := 10800

/-- A pickup or progress check continues only within its original phase and identity. -/
def sameObservation (samePhase sameEvent : Bool) : Bool := samePhase && sameEvent

theorem changed_event_starts_over (samePhase : Bool) :
    sameObservation samePhase false = false := by simp [sameObservation]

/-- Only rejection of this generation on this revision reopens pickup without a revision. -/
def datesPickup (rejected sameRevision sameGeneration : Bool) : Bool :=
  rejected && sameRevision && sameGeneration

theorem only_current_rejection_dates_pickup (rejected sameRevision sameGeneration : Bool) :
    datesPickup rejected sameRevision sameGeneration = true ↔
      rejected = true ∧ sameRevision = true ∧ sameGeneration = true := by
  simp [datesPickup, and_assoc]

/-- A progress check or report stays outstanding through a hold, delivery or receipt. -/
def risk (age : Nat) (paused told routed : Bool) : String :=
  if paused then "paused"
  else if age < period then "watching"
  else if told then "outstanding"
  else if routed then "notify"
  else "awaiting route"

def includeGoal (closed previouslyOpen newlyOutcome : Bool) : Bool :=
  !closed || previouslyOpen || newlyOutcome

theorem a_goal_is_included_exactly_when_open_previously_open_or_newly_concluded
    (closed previouslyOpen newlyOutcome : Bool) :
    includeGoal closed previouslyOpen newlyOutcome = true ↔
      closed = false ∨ previouslyOpen = true ∨ newlyOutcome = true := by
  cases closed <;> cases previouslyOpen <;> cases newlyOutcome <;> decide

def departure (assessed : Bool) : String :=
  if assessed then "assessed" else "no longer current"

theorem no_repeat (age : Nat) (paused routed : Bool) :
    risk age paused true routed ≠ "notify" := by
  unfold risk
  split <;> simp_all
  split <;> decide

theorem old_report_reaches_main (age : Nat) (old : period ≤ age) :
    risk age false false true = "notify" := by
  simp [risk, Nat.not_lt.mpr old]

-- These are directions for a person. The queue still owns every landing decision.
def followUp (paused ready running : Bool) (step : String) : String :=
  if paused then "Respect the recorded wait and check its release"
  else if ready && step == "" then "Main to check pickup eligibility, available machines and slot holds before intervening"
  else if running then "Main to check progress with the owner against the original and verify consumer effect. This does not establish a stall"
  else if step == "" then "Main to verify scope, installation and judge handoff"
  else step

theorem waits_override_queue (ready running : Bool) (step : String) :
    followUp true ready running step = followUp true false false "" := by rfl

theorem unpaused_report_or_pickup_keeps_board_step (ready : Bool) (step : String) (present : step ≠ "") :
    followUp false ready false step = step := by simp [followUp, present]

def readable : String :=
  "A periodic device is due once the clock reaches its next due time. A due device starts only when no run for it is dangling; a dangling run is uncertain and never refires. A finished run advances the next due by the stored interval. A duplicate record of the same due names the same run key and creates no second run. A restarted controller keeps the stored record, so a missed due fires once when no run is dangling or stays uncertain when one is. The goal premortem samples accepted work every three hours. An unpaused report waiting at least three hours gets one notice to main. An unpaused task still ready at two observations gets one pickup check after three hours from its current revision or matching rejection. The same running sortie observed at least three hours apart gets one progress check unless paused. Posting is not assessment.\n"

def rustSource : String := ""

def tlaSource : String :=
  "---- MODULE ScheduleRules ----\n" ++
  "EXTENDS Naturals\n" ++
  "Due(now, next) == next <= now\n" ++
  "ShouldStart(due, dangling) == due /\\ ~dangling\n" ++
  "Uncertain(dangling) == dangling\n" ++
  "NextDue(finished, interval) == finished + interval\n" ++
  "====\n"

end AcSchedule
