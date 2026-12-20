import Landing.Retire
import Landing.Review
import Landing.Serial
import Lean
import Translate

namespace AcLanding

/-- Identity and CI checks are separated so translated sample products remain bounded. -/
def headMatches (reported : String) (head : Option String) : Bool := head == some reported

def currentTest (head base testedHead testedBase testedMerge : Option String) : Bool :=
  head.isSome && base.isSome && testedMerge.isSome &&
    testedHead == head && testedBase == base

def mergeProven (ci head testedHead testedBase testedMerge mergedCommit : Option String) : Bool :=
  mergedCommit.isNone || (ci == some "success" && head.isSome &&
    testedHead == head && testedBase.isSome && testedMerge == mergedCommit)

def ciFailure (conflict current : Bool) (ci : Option String) : Bool :=
  conflict || (current && ci == some "failure")
def ciSuccess (current : Bool) (ci : Option String) : Bool := current && ci == some "success"

/-- Main must be green on its original push attempt, including the aggregate job. -/
def originalPush (attempt jobAttempt : Nat) : Bool := attempt == 1 && jobAttempt == 1

def blocksLanding (related superseded unanswered current : Bool) : Bool :=
  related && !superseded && unanswered && current

/-- Workspace questions arrive in asked order. Only a later eligible decision on this report
replaces one. The commander's and main's decisions are folded separately. -/
def latestDecision (earlier : Option Bool) (sameReport superseded eligible installOption approved : Bool) : Option Bool :=
  if sameReport && !superseded && eligible && installOption then some approved else earlier

theorem later_decision_replaces_earlier (e : Option Bool) (a : Bool) : latestDecision e true false true true a = some a := by rfl

theorem ineligible_question_keeps_earlier (earlier : Option Bool)
    (same superseded eligible option approved : Bool)
    (h : same = false ∨ superseded = true ∨ eligible = false ∨ option = false) :
    latestDecision earlier same superseded eligible option approved = earlier := by
  rcases h with h | h | h | h <;> simp [latestDecision, h]

def captureRoom (entries : Nat) : Bool := entries < 4

def capturedTree (expected actual : Option String) : Bool := expected.isNone || expected == actual

def screenPath (web markdown workspaceTest : Bool) : Bool := web && !markdown && !workspaceTest

def screensReady (web : Bool) (changed : Option Bool) : Bool := !web || changed.isSome

def illustrated (changed : Option Bool) (attached : Bool) : Bool := !(changed == some true) || attached

def decisionClear (pending screen requested approved : Bool) : Bool := !pending && (!(screen || requested) || approved)

/-- An unanswered commander question leaves the decision to the commander unless the commander
settled it, or it belongs to an older report and was withdrawn. A stale question still counts. -/
def commanderUnsettled (forCommander related answered settled thisReport outstanding : Bool) : Bool :=
  forCommander && related && !answered && !settled && (thisReport || outstanding)

/-- A question outside this task and its affects list cannot hold the task.
It can still be the successor settling a different question. -/
theorem unrelated_question_cannot_hold (s u c f a settled outstanding : Bool) :
    blocksLanding false s u c = false ∧
    commanderUnsettled f false a settled false outstanding = false := by
  simp [blocksLanding, commanderUnsettled]

/-- A replacement carries a commander question only when it is also for the commander and, for an
installation question, asks the same report's exact install option again. Anything else, including
another head, leaves the original in force. -/
def carriedBy (commanderSuccessor installQuestion sameDecision : Bool) : Bool :=
  commanderSuccessor && (!installQuestion || sameDecision)

theorem only_the_same_decision_carries_an_install_question (commanderSuccessor : Bool) :
    carriedBy commanderSuccessor true false = false := by
  cases commanderSuccessor <;> rfl

theorem closed_question_on_an_older_report_never_vetoes (f r a s : Bool) :
    commanderUnsettled f r a s false false = false := by
  cases f <;> cases r <;> cases a <;> cases s <;> rfl

theorem withdrawing_this_reports_commander_question_keeps_the_veto (outstanding : Bool) :
    commanderUnsettled true true false false true outstanding = true := by
  cases outstanding <;> rfl

/-- The commander's decision on this report wins. Otherwise main decides unless vetoed. -/
def installDecision (commander : Option Bool) (vetoed : Bool) (main : Option Bool) : Option Bool :=
  match commander with
  | some choice => some choice
  | none => if vetoed then none else main

/-- Only a question for the commander may replace one asked of the commander, open or answered,
so another actor cannot clear a pending or held decision by asking again. -/
def displacesCommander (replaces lastCommander nextCommander : Bool) : Bool :=
  replaces && lastCommander && !nextCommander

theorem only_a_commander_question_replaces_a_commander_question (replaces next : Bool)
    (h : displacesCommander replaces true next = false) : replaces = false ∨ next = true := by
  cases replaces <;> cases next <;> simp_all [displacesCommander]

/-- The whole installation decision as land and the queue evaluate it. A commander hold, an
unsettled commander question or any recorded choice asks for a decision just as changed pixels and
a decision report do, and only the resulting choice can approve. -/
def installClear (pending screen requested held unsettled : Bool) (commander main : Option Bool) : Bool :=
  decisionClear pending screen (requested || held || unsettled || commander.isSome || main.isSome)
    (installDecision commander (held || unsettled) main == some true)

theorem a_commander_hold_or_unsettled_question_needs_the_commander
    (pending screen requested held unsettled : Bool) (main : Option Bool) (h : held = true ∨ unsettled = true) :
    installClear pending screen requested held unsettled none main = false := by
  rcases h with h | h <;> simp [installClear, decisionClear, installDecision, h]

theorem commander_approval_on_this_report_clears_without_pending
    (screen requested held unsettled : Bool) (main : Option Bool) :
    installClear false screen requested held unsettled (some true) main = true := by
  simp [installClear, decisionClear, installDecision]

theorem main_approval_clears_only_without_a_hold (screen requested : Bool) :
    installClear false screen requested false false none (some true) = true := by
  simp [installClear, decisionClear, installDecision]

theorem changed_pixels_need_a_choice (pending requested held unsettled : Bool) :
    installClear pending true requested held unsettled none none = false := by
  simp [installClear, decisionClear, installDecision]

theorem latest_screen_answer (prior main : Option Bool) (pending req held openQ attached chose : Bool) :
    installClear pending true req held openQ
      (latestDecision prior true false true true (illustrated (some true) attached && chose)) main =
    (!pending && (attached && chose)) := by rfl

theorem routine_without_records_is_clear : installClear false false false false false none none = true := by rfl

/-- A hold is itself a choice. Only an outstanding installation choice without
a pending question or a commander reservation belongs to main. -/
def needsMainInstall (pending screen requested held unsettled : Bool)
    (commander main : Option Bool) : Bool :=
  !pending && (screen || requested) && !held && !unsettled &&
    commander.isNone && main.isNone

theorem notice_requires_missing_choice (p s r h u : Bool) (c m : Option Bool)
    (wake : needsMainInstall p s r h u c m = true) :
    installClear p s r h u c m = false ∧ p = false ∧ h = false ∧ u = false ∧
      c = none ∧ m = none := by
  simp [needsMainInstall, and_assoc] at wake
  obtain ⟨rfl, need, rfl, rfl, rfl, rfl⟩ := wake
  rcases need with a | a <;> simp [installClear, decisionClear, installDecision, a]

def manualClear (currentReport decision sameBase mergeable reviewed sameHead : Bool) : Bool :=
  currentReport && decision && sameBase && mergeable && reviewed && sameHead

theorem screen_needs_approval (pending requested : Bool) :
    decisionClear pending true requested false = false := by simp [decisionClear]

theorem manual_clear_exactly (report decision base mergeable reviewed head : Bool) :
    manualClear report decision base mergeable reviewed head = true ↔
      report ∧ decision ∧ base ∧ mergeable ∧ reviewed ∧ head := by simp [manualClear, and_assoc]
theorem only_choice_missing (r d b m v h : Bool) :
    (manualClear r d b m v h = false ∧ manualClear r true b m v h = true) ↔
      r ∧ ¬d ∧ b ∧ m ∧ v ∧ h := by cases d <;> simp [manualClear, and_assoc]

/-- After exact request replay, only a matching authenticated receipt for the
original main's comment can stand across a handoff. -/
def reviewReplay (wasMain authenticated sameActor sameKey sameComment sameThread : Bool) : Bool :=
  wasMain && authenticated && sameActor && sameKey && sameComment && sameThread

theorem review_replay_requires_original_receipt (main auth actor key comment thread : Bool)
    (h : reviewReplay main auth actor key comment thread = true) :
    main = true ∧ auth = true ∧ actor = true ∧ key = true ∧ comment = true ∧ thread = true := by
  simpa [reviewReplay, and_assoc] using h

def mainRed (mainCi : Option String) : Bool := mainCi == some "failure"
def infraFailure (ci : Option String) : Bool :=
  ci == some "cancelled" || ci == some "startup_failure" || ci == some "timed_out"

theorem infraFailure_iff (ci : Option String) : infraFailure ci = true ↔
      ci = some "cancelled" ∨ ci = some "startup_failure" ∨ ci = some "timed_out" := by
  simp [infraFailure, or_assoc]

def testFailure (ci : Option String) : Bool := ci == some "failure"
def rerunAllowed (attempts : Nat) : Bool := attempts < 1
def conflictResumeAllowed (rounds : Nat) : Bool := rounds < 3
def reviewAllowed (rounds : Nat) : Bool := rounds < 2

structure Facts where
  present : Bool
  matching : Bool
  failed : Bool
  tested : Bool
  merged : Bool
  installed : Bool
  deriving Repr, DecidableEq

inductive Action where
  | open | wait | retry | merge | enqueue | install | done | rerun
  deriving Repr, DecidableEq

/-- CI facts refer to the observed current base and the exact report head. -/
def action (f : Facts) : Action :=
  if !f.present then .open
  else if !f.matching then .wait
  else if f.merged then (if f.installed then .done else .install)
  else if f.failed then .retry
  else if f.tested then .merge
  else .wait

/-- Whether CI still shows the failure the recorded rerun was asked from: the same run at the
recorded attempt or earlier, within half an hour of asking. A later attempt or another run is the
rerun's own result, and a rerun still unseen after half an hour counts as spent, so an uncertain
request can neither repeat the rerun nor hold the report forever. -/
def rerunWaits (sameRun : Bool) (observed recorded ageS : Nat) : Bool :=
  sameRun && observed ≤ recorded && ageS < 1800

theorem stale_attempt_waits (attempt : Nat) : rerunWaits true attempt attempt 0 = true := by
  simp [rerunWaits]

theorem later_attempt_is_the_rerun (observed recorded ageS : Nat) (h : recorded < observed) :
    rerunWaits true observed recorded ageS = false := by
  simp [rerunWaits]; omega

theorem unseen_rerun_expires (sameRun : Bool) (observed recorded : Nat) :
    rerunWaits sameRun observed recorded 1800 = false := by
  simp [rerunWaits]

/-- A Verify failure as the ac queue acts on it: none, or a failure whose single same-tree rerun
is not asked yet (`fresh`), asked but not yet visible (`pending`), or already spent. -/
inductive Failure where
  | none | fresh | pending | spent
  deriving DecidableEq, Repr

/-- `rerunPending` holds while the requested rerun's result is not yet visible; `rerunSpent` holds
once it is, or when the run cannot be rerun. -/
def failure (ci : Option String) (rerunPending rerunSpent : Bool) : Failure :=
  if !(testFailure ci || infraFailure ci) then .none
  else if rerunPending then .pending
  else if rerunSpent then .spent
  else .fresh

theorem failure_none_iff (ci : Option String) (pending spent : Bool) :
    failure ci pending spent = .none ↔ testFailure ci = false ∧ infraFailure ci = false := by
  unfold failure
  cases testFailure ci <;> cases infraFailure ci <;> cases pending <;> cases spent <;> simp

theorem first_failure_is_fresh (ci : Option String)
    (failed : testFailure ci = true ∨ infraFailure ci = true) :
    failure ci false false = .fresh := by
  rcases failed with h | h <;> simp [failure, h]

/-- A durable attempt supersedes all new integration work, even on restart.
A failed Verify run needs the worker's repair and must not hold later reports, but first its
failed jobs rerun once on the same tree, so one unrelated flaky test does not cost a repair round. -/
def serialAction (held proven installed conflict blocker observed : Bool) (failed : Failure) :
    Action :=
  if held then
    if !proven then .wait else if installed then .done else .install
  else if conflict || blocker then .retry
  else if failed == .fresh then .rerun
  else if failed == .pending then .wait
  else if failed == .spent then .retry
  else if observed then .wait else .open

theorem uncertain_serial_merge_holds (installed conflict blocker observed : Bool) (f : Failure) :
    serialAction true false installed conflict blocker observed f = .wait := by rfl

theorem serial_repair_requires_finding (held proven installed conflict blocker observed : Bool)
    (f : Failure) (h : serialAction held proven installed conflict blocker observed f = .retry) :
    held = false ∧ (conflict = true ∨ blocker = true ∨ f = .spent) := by
  simp only [serialAction] at h
  cases f <;> split at h <;> grind

theorem serial_failure_reruns_once (observed : Bool) (f : Failure) (failed : f ≠ .none) :
    serialAction false false false false false observed f =
      if f == .fresh then .rerun else if f == .pending then .wait else .retry := by
  cases f <;> simp_all [serialAction]

/-- A parked decision waits only on the base it was integrated on. When main has moved past it,
it may re-enter the lane if its only blocker is main's missing choice and no other report already
waits for main's choice on the current base. A moved base is known only from local Git; an unknown
base keeps the wait. Re-entry builds a new integration, so no earlier approval applies to it. -/
def serialParked (clear needsMain moved otherAwaiting : Bool) : Bool := !clear && !(needsMain && moved && !otherAwaiting)

theorem serial_reentry_exactly (clear needsMain moved other : Bool) :
    serialParked clear needsMain moved other = false ↔
      clear = true ∨ (needsMain = true ∧ moved = true ∧ other = false) := by
  cases clear <;> simp [serialParked, and_assoc]

theorem reentry_preserves_every_recorded_hold (p s r h u : Bool) (c m : Option Bool)
    (moved other : Bool)
    (free : serialParked false (needsMainInstall p s r h u c m) moved other = false) :
    p = false ∧ h = false ∧ u = false ∧ c = none ∧ m = none ∧ moved = true ∧ other = false := by
  cases hn : needsMainInstall p s r h u c m
  · simp [serialParked, hn] at free
  · obtain ⟨-, rfl, rfl, rfl, rfl, rfl⟩ := notice_requires_missing_choice p s r h u c m hn
    simp [serialParked, hn] at free
    exact ⟨rfl, rfl, rfl, rfl, rfl, free.1, free.2⟩

/-- A current explicit choice buys one preflight, never readiness. -/
def serialPriority (ready clear approved current : Bool) : Nat :=
  if ready then 2 else if clear && approved && current then 1 else 0

theorem recheck_requires_current_answer (c a v : Bool) : serialPriority false c a v = 1 ↔ c && a && v := by
  cases c <;> cases a <;> cases v <;> decide

/-- Deliveries use journal sequence and turn zero. A claim follows all deliveries
through the current sequence and breaks ties by durable claim order. -/
def serialEarlier (seq turn other prior : Nat) : Bool := seq < other || (seq == other && turn < prior)
def serialPrefer (parked empty : Bool) (priority previous : Nat) (earlier : Bool) : Bool :=
  !parked && (empty || previous < priority || (priority == previous && earlier))

theorem parked_never_selected (empty earlier : Bool) (p q : Nat) : serialPrefer true empty p q earlier = false := by simp [serialPrefer]

theorem higher_priority_wins_both_orders (a b : Bool) (p q : Nat) (h : q < p) :
    serialPrefer false false p q a = true ∧ serialPrefer false false q p b = false := by
  simp [serialPrefer, h, Nat.not_lt.mpr (Nat.le_of_lt h), Nat.ne_of_lt h]

theorem ready_then_answer_then_fresh (a b : Bool) :
    let ready := serialPriority true false false false
    let answer := serialPriority false true true true
    let fresh := serialPriority false false false false
    serialPrefer false false ready answer a && serialPrefer false false answer fresh b &&
    !serialPrefer false false answer ready b && !serialPrefer false false fresh answer a := by
  simp [serialPriority, serialPrefer]

theorem claim_between_waiters_and_arrivals (p s t high last next : Nat)
    (hs : s ≤ high) (ht : t ≤ last) (hn : high < next) :
    serialPrefer false false p p (serialEarlier s t high (last+1)) = true ∧
    serialPrefer false false p p (serialEarlier high (last+1) s t) = false ∧
    serialPrefer false false p p (serialEarlier high (last+1) next 0) = true ∧
    serialPrefer false false p p (serialEarlier next 0 high (last+1)) = false := by
  simp [serialPrefer, serialEarlier] <;> omega

/-- A finished attempt or a hold without outstanding work gives up priority.
A saved decision replaces the snapshot separately. -/
def serialRelease (finished hold inFlight : Bool) : Bool :=
  finished || (hold && !inFlight)

theorem idle_hold_loses_priority : serialRelease false true false = true := by rfl

theorem in_flight_keeps_priority (hold : Bool) :
    serialRelease false hold true = false := by simp [serialRelease]

/-- The built-in GitHub adapter merges the exact head without an update round.
CI on the pull request already covers the merged result, so a changed head
retires the attempt and a red main freezes merges. Runner, install, cancel
and timeout are infra and rerun once on the same head; a test failure never
reruns and is reported with its run identity. -/
structure ShaFacts where
  present : Bool
  merged : Bool
  installed : Bool
  merging : Bool
  conflict : Bool
  current : Bool
  mainRed : Bool
  rerunAttempted : Bool
  reviewBlocked : Bool
  reviewPassed : Bool
  alreadyFailing : Bool
  ci : Option String

def shaAction (f : ShaFacts) : Action :=
  if !f.present then .open
  else if f.merged then (if f.installed then .done else .install)
  else if f.merging then .wait
  else if f.conflict || f.reviewBlocked then .retry
  else if !f.reviewPassed || !f.current then .wait
  else if infraFailure f.ci && !f.rerunAttempted then .rerun
  else if infraFailure f.ci then .retry
  else if testFailure f.ci && f.alreadyFailing then .wait
  else if testFailure f.ci then .retry
  else if f.mainRed then .wait
  else if f.ci == some "success" then .merge
  else .wait

theorem sha_merge_requires_current_success (f : ShaFacts) (h : shaAction f = .merge) :
    f.present = true ∧ f.merged = false ∧ f.merging = false ∧ f.conflict = false ∧
      f.mainRed = false ∧ f.reviewBlocked = false ∧ f.reviewPassed = true ∧ f.current = true ∧ f.ci = some "success" := by
  simp only [shaAction, infraFailure, testFailure] at h
  repeat' (first | split at h | simp_all)

theorem sha_review_missing_waits (f : ShaFacts) (present : f.present = true)
    (unmerged : f.merged = false) (notMerging : f.merging = false) (clean : f.conflict = false)
    (review : f.reviewBlocked = false) (missing : f.reviewPassed = false) : shaAction f = .wait := by
  simp [shaAction, present, unmerged, notMerging, clean, review, missing]

theorem sha_red_main_waits (f : ShaFacts) (present : f.present = true)
    (unmerged : f.merged = false) (notMerging : f.merging = false) (clean : f.conflict = false)
    (review : f.reviewBlocked = false) (passed : f.reviewPassed = true) (current : f.current = true)
    (red : f.mainRed = true) (ok : f.ci = some "success") : shaAction f = .wait := by
  simp [shaAction, present, unmerged, notMerging, clean, review, passed, current, red, ok, infraFailure, testFailure]

theorem sha_already_failing_waits (f : ShaFacts) (present : f.present = true)
    (unmerged : f.merged = false) (notMerging : f.merging = false) (clean : f.conflict = false)
    (review : f.reviewBlocked = false) (passed : f.reviewPassed = true) (current : f.current = true)
    (failed : testFailure f.ci = true) (ninja : infraFailure f.ci = false)
    (already : f.alreadyFailing = true) : shaAction f = .wait := by
  simp [shaAction, present, unmerged, notMerging, clean, review, passed, current, failed, ninja, already]

theorem sha_infra_reruns_once (f : ShaFacts) (present : f.present = true)
    (unmerged : f.merged = false) (notMerging : f.merging = false) (clean : f.conflict = false)
    (review : f.reviewBlocked = false) (passed : f.reviewPassed = true) (current : f.current = true)
    (infra : infraFailure f.ci = true) :
    shaAction f = if f.rerunAttempted then .retry else .rerun := by
  cases h : f.rerunAttempted <;> simp [shaAction, present, unmerged, notMerging, clean, review, passed, current, infra, h]

theorem sha_rerun_irrelevant_when_settled (f : ShaFacts) (attempted : Bool)
    (settled : f.merged = true ∨ infraFailure f.ci = false) :
    shaAction { f with rerunAttempted := attempted } = shaAction f := by
  rcases settled with merged | checked
  · simp [shaAction, merged]
  · simp [shaAction, checked]

theorem sha_test_failure_retries_without_rerun (f : ShaFacts) (present : f.present = true)
    (unmerged : f.merged = false) (notMerging : f.merging = false) (clean : f.conflict = false)
    (review : f.reviewBlocked = false) (passed : f.reviewPassed = true) (current : f.current = true)
    (failed : testFailure f.ci = true) (ninja : infraFailure f.ci = false)
    (fresh : f.alreadyFailing = false) : shaAction f = .retry := by
  simp [shaAction, present, unmerged, notMerging, clean, review, passed, current, failed, ninja, fresh]

/-- A reported task whose repair the queue requested, or whose repair bound it reported exhausted,
returns to ready by main's rejection when nobody resumed it in time: five minutes, or an hour while
a worker still holds a slot for the task, since it may be repairing; past the hour that slot is
treated as abandoned. Landing still pursuing that report holds it, and the rejection keeps the
report, its checkpoint commit and the request. -/
def repairHandoff (reported requested progressing held : Bool) (ageMs : Nat) : Bool :=
  reported && requested && !progressing && (if held then 3600000 ≤ ageMs else 300000 ≤ ageMs)

theorem repair_handoff_iff (reported requested progressing held : Bool) (ageMs : Nat) :
    repairHandoff reported requested progressing held ageMs = true ↔
      reported = true ∧ requested = true ∧ progressing = false ∧
        (if held = true then 3600000 ≤ ageMs else 300000 ≤ ageMs) := by
  cases reported <;> cases requested <;> cases progressing <;> cases held <;>
    simp [repairHandoff]

theorem repair_handoff_waits_for_grace :
    repairHandoff true true false false 299999 = false ∧
      repairHandoff true true false false 300000 = true ∧
      repairHandoff true true false true 3599999 = false ∧
      repairHandoff true true false true 3600000 = true := by decide

theorem a_held_slot_only_delays_the_handoff (reported requested progressing : Bool) (ageMs : Nat)
    (h : repairHandoff reported requested progressing true ageMs = true) :
    repairHandoff reported requested progressing false ageMs = true := by
  cases reported <;> cases requested <;> cases progressing <;> simp_all [repairHandoff] <;> omega

/-- Queue policy qualification is an observation of the protected remote configuration. -/
structure QueueFacts where
  present : Bool
  policy : Bool
  matching : Bool
  attempted : Bool
  merged : Bool
  verified : Bool
  installed : Bool

def queueAction (f : QueueFacts) (state : Option String) : Action :=
  if !f.present then (if f.attempted then .wait else .open)
  else if !f.policy || !f.matching then .wait
  else if state == some "unqueued" then (if f.attempted then .wait else .enqueue)
  else if state == some "failed" then .retry
  else if state == some "merged" && f.merged && f.verified then
    if f.installed then .done else .install
  else .wait

def queueUnprotected (state : Option String) (attempted fenced conflict : Bool) : Bool :=
  (state == some "queued" || state == some "merged" || state == some "failed") &&
    (!attempted || !fenced) && !(state == some "failed" && conflict && !attempted && !fenced)

def releaseFence (queue merged : Bool) (a : Action) : Bool :=
  a == .done || a == .retry || (a == .wait && !queue && !merged)

theorem attempted_queue_never_reopens_or_reenqueues (present policy matching : Bool)
    (state : Option String) (merged verified installed : Bool) :
    queueAction ⟨present, policy, matching, true, merged, verified, installed⟩ state ≠ .open ∧
    queueAction ⟨present, policy, matching, true, merged, verified, installed⟩ state ≠ .enqueue := by
  simp [queueAction]
  repeat' (first | split | simp_all)

theorem uncertain_queue_wait_keeps_fence (merged : Bool) : releaseFence true merged .wait = false := by cases merged <;> rfl

theorem queued_without_fence_is_unprotected (attempted conflict : Bool) :
    queueUnprotected (some "queued") attempted false conflict = true := by
  cases attempted <;> cases conflict <;> rfl

theorem missing_base_cannot_prove_current_test (head testedHead testedBase testedMerge : Option String) :
    currentTest head none testedHead testedBase testedMerge = false := by simp [currentTest]

theorem merge_requires_matching_success (f : Facts) (h : action f = .merge) :
    f.present = true ∧ f.matching = true ∧ f.failed = false ∧ f.tested = true ∧ f.merged = false := by
  obtain ⟨e, m, f, t, g, i⟩ := f
  cases e <;> cases m <;> cases f <;> cases t <;> cases g <;> cases i <;> simp_all [action]

rust_module rules where
  emit_fn headMatches
  emit_fn currentTest
  emit_fn mergeProven
  emit_fn ciFailure
  emit_fn ciSuccess
  emit_fn originalPush
  emit_fn docsAttempt
  emit_fn reviewSlot
  emit_fn reviewCurrent
  emit_fn blocksLanding
  emit_fn latestDecision
  emit_fn captureRoom
  emit_fn capturedTree
  emit_fn screenPath
  emit_fn screensReady
  emit_fn illustrated
  emit_fn decisionClear
  emit_type MainChoice
  emit_fn mainChoice
  emit_fn carriedBy
  emit_fn commanderUnsettled
  emit_fn installDecision
  emit_fn installClear
  emit_fn needsMainInstall
  emit_fn serialParked
  emit_type Retirement
  emit_fn retirement
  emit_fn retirementDue
  emit_fn displacesCommander
  emit_fn manualClear
  emit_fn reviewReplay
  emit_fn serialEntry
  emit_fn serialLoad
  emit_fn serialTurn
  emit_fn serialPriority
  emit_fn serialRescan
  emit_fn serialYield
  emit_fn serialEarlier
  emit_fn serialPrefer
  emit_fn serialRelease
  emit_fn mainRed
  emit_fn infraFailure
  emit_fn testFailure
  emit_fn reviewBlocked
  emit_fn reviewPassed
  emit_fn reviewAnswered
  emit_fn rerunAllowed
  emit_fn conflictResumeAllowed
  emit_fn reviewAllowed
  emit_fn continueSilence
  emit_fn alternativeReview
  emit_type Facts
  emit_type Action "#[derive(serde::Serialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_fn rerunWaits
  emit_type Failure
  emit_fn failure
  emit_fn serialAction
  emit_type ShaFacts
  emit_fn shaAction
  emit_fn repairHandoff
  emit_fn reviewerVerdict
  emit_fn combineReview
  emit_type QueueFacts
  emit_fn action
  emit_fn queueAction
  emit_fn queueUnprotected
  emit_fn releaseFence

def rustSource : String := "// Generated from journal/spec/Landing.lean.\n" ++ rules.rust
end AcLanding
