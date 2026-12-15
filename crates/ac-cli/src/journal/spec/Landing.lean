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

/-- Scan newest first. A stale or malformed decision supersedes earlier passes. -/
def reviewSlot (sameTask sameReport wasMain : Bool) : Bool :=
  sameTask && sameReport && wasMain

def reviewCurrent (original sameReceipt internal passing distinctRefs : Bool) : Bool :=
  original && sameReceipt && (!(internal && passing) || distinctRefs)

theorem review_requires_exact_evidence (original same internal passing refs : Bool)
    (h : reviewCurrent original same internal passing refs = true) : original = true ∧ same = true := by
  exact (Bool.and_eq_true_iff.mp (Bool.and_eq_true_iff.mp h).1)

theorem internal_pass_requires_refs (original same refs : Bool)
    (h : reviewCurrent original same true true refs = true) : refs = true := by
  simpa [reviewCurrent] using (Bool.and_eq_true_iff.mp h).2

def blocksLanding (related superseded unanswered current mending : Bool) : Bool :=
  related && !superseded && unanswered && (current || mending)

/-- Workspace questions arrive in asked order. Only a later eligible decision on this report
replaces one. The commander's and main's decisions are folded separately. -/
def latestDecision (earlier : Option Bool) (sameReport superseded eligible installOption approved : Bool) : Option Bool :=
  if sameReport && !superseded && eligible && installOption then some approved else earlier

theorem later_decision_replaces_earlier (earlier : Option Bool) (approved : Bool) :
    latestDecision earlier true false true true approved = some approved := by rfl

theorem ineligible_question_keeps_earlier (earlier : Option Bool)
    (same superseded eligible option approved : Bool)
    (h : same = false ∨ superseded = true ∨ eligible = false ∨ option = false) :
    latestDecision earlier same superseded eligible option approved = earlier := by
  rcases h with h | h | h | h <;> simp [latestDecision, h]

def captureRoom (entries : Nat) : Bool := entries < 4

def capturedTree (expected actual : Option String) : Bool :=
  expected.isNone || expected == actual

def screenPath (web markdown : Bool) : Bool := web && !markdown

def screensReady (web : Bool) (changed : Option Bool) : Bool :=
  !web || changed.isSome

def illustrated (changed : Option Bool) (attached : Bool) : Bool :=
  !(changed == some true) || attached

def decisionClear (pending screen requested approved : Bool) : Bool :=
  !pending && (!(screen || requested) || approved)

/-- Main may decide only on its own question, written as main, with grounds, on this report,
and with no commander message after the question. -/
def mainEligible (selfAsked askedAsMain answeredAsMain grounded quiet : Bool) : Bool :=
  selfAsked && askedAsMain && answeredAsMain && grounded && quiet

/-- An unanswered commander question leaves the decision to the commander unless the commander
settled it, or it belongs to an older report and was withdrawn. A stale question still counts. -/
def commanderUnsettled (forCommander related answered settled thisReport outstanding : Bool) : Bool :=
  forCommander && related && !answered && !settled && (thisReport || outstanding)

/-- A question outside this task and its affects list cannot hold the task.
It can still be the successor settling a different question. -/
theorem unrelated_question_cannot_hold (s u c m f a settled outstanding : Bool) :
    blocksLanding false s u c m = false ∧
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

theorem routine_without_records_is_clear :
    installClear false false false false false none none = true := by rfl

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

def manualClear (currentReport decision mainGreen mergeable reviewed verified : Bool) : Bool :=
  currentReport && decision && mainGreen && mergeable && reviewed && verified

theorem screen_needs_approval (pending requested : Bool) :
    decisionClear pending true requested false = false := by simp [decisionClear]

theorem manual_requires_clearance (report decision green mergeable reviewed verified : Bool)
    (h : manualClear report decision green mergeable reviewed verified = true) :
    report = true ∧ decision = true ∧ green = true ∧ mergeable = true ∧
      reviewed = true ∧ verified = true := by
  simp [manualClear, and_assoc] at h
  exact h

/-- After exact request replay, only a matching authenticated receipt for the
original main's comment can stand across a handoff. -/
def reviewReplay (wasMain authenticated sameActor sameKey sameComment sameThread : Bool) : Bool :=
  wasMain && authenticated && sameActor && sameKey && sameComment && sameThread

theorem review_replay_requires_original_receipt (main auth actor key comment thread : Bool)
    (h : reviewReplay main auth actor key comment thread = true) :
    main = true ∧ auth = true ∧ actor = true ∧ key = true ∧ comment = true ∧ thread = true := by
  simpa [reviewReplay, and_assoc] using h

def serialEntry (gatePassed unique : Bool) (mode : Option String) : Bool :=
  gatePassed && unique && (mode == some "routine" || mode == some "decision")

/-- An installation reservation admits only its owner and must be unique. -/
def serialTurn (owner : Bool) (reservations : Nat) : Bool :=
  reservations == 1 && owner

theorem only_owner_resumes (owner : Bool) (n : Nat)
    (turn : serialTurn owner n = true) : owner = true ∧ n = 1 := by
  simp [serialTurn] at turn
  exact turn.symm

def serialLoad (active ready fenced : Bool) : Bool := active && (ready || fenced)

theorem waiting_is_free (active : Bool) : serialLoad active false false = false := by
  simp [serialLoad]

def mainRed (mainCi : Option String) : Bool := mainCi == some "failure"
def infraFailure (ci : Option String) : Bool :=
  ci == some "cancelled" || ci == some "startup_failure" || ci == some "timed_out"
def testFailure (ci : Option String) : Bool := ci == some "failure"
def reviewBlocked (review : Option String) : Bool := review == some "blocker"
def reviewPassed (review : Option String) : Bool := review == some "pass"
def rerunAllowed (attempts : Nat) : Bool := attempts < 1
def conflictResumeAllowed (rounds : Nat) : Bool := rounds < 3
def reviewAllowed (rounds : Nat) : Bool := rounds < 2
def continueSilence (sameRevision utcOrdered tickOrdered : Bool) : Bool :=
  sameRevision && utcOrdered && tickOrdered

/-- Alternative review opens after twenty minutes of empty results on the same revision. -/
def alternativeReview (sameRevision allEmpty : Bool) (elapsedMillis : Nat) : Bool :=
  sameRevision && allEmpty && elapsedMillis >= 1200000

theorem alternative_review_requires_empty_wait (sameRevision allEmpty : Bool) (elapsedMillis : Nat)
    (h : alternativeReview sameRevision allEmpty elapsedMillis = true) :
    sameRevision = true ∧ allEmpty = true ∧ elapsedMillis >= 1200000 := by
  simpa [alternativeReview, and_assoc] using h

theorem alternative_review_opens_at_twenty_minutes :
    alternativeReview true true 1200000 = true := by decide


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

/-- A durable attempt supersedes all new integration work, even on restart.
A failed Verify run needs the worker's repair and must not hold later reports. -/
def serialAction (held proven installed conflict blocker observed : Bool)
    (ci : Option String) : Action :=
  if held then
    if !proven then .wait else if installed then .done else .install
  else if conflict || blocker || ci == some "failure" || ci == some "cancelled" ||
      ci == some "startup_failure" || ci == some "timed_out" then .retry
  else if observed then .wait else .open

theorem uncertain_serial_merge_holds (installed conflict blocker observed : Bool)
    (ci : Option String) :
    serialAction true false installed conflict blocker observed ci = .wait := by rfl

theorem serial_repair_requires_finding (held proven installed conflict blocker observed : Bool)
    (ci : Option String) (h : serialAction held proven installed conflict blocker observed ci = .retry) :
    held = false ∧ (conflict = true ∨ blocker = true ∨ ci = some "failure" ∨
      ci = some "cancelled" ∨ ci = some "startup_failure" ∨ ci = some "timed_out") := by
  simp only [serialAction] at h
  split at h <;> grind

/-- A parked decision waits only on the base it was integrated on. When main has moved past it,
it may re-enter the lane if its only blocker is main's missing choice and no other report already
waits for main's choice on the current base. A moved base is known only from local Git; an unknown
base keeps the wait. Re-entry builds a new integration, so no earlier approval applies to it. -/
def serialParked (clear needsMain moved otherAwaiting : Bool) : Bool :=
  !clear && !(needsMain && moved && !otherAwaiting)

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

theorem recheck_requires_current_answer (c a v : Bool) :
    serialPriority false c a v = 1 ↔ c && a && v := by
  cases c <;> cases a <;> cases v <;> decide

/-- Scan in delivery order after the reservation and any in-flight publication.
A candidate must improve strictly on the current choice to displace it. -/
def serialPrefer (parked empty : Bool) (priority previous attempts prior : Nat) : Bool :=
  !parked && (empty || previous < priority || (priority == previous && attempts < prior))

theorem parked_never_selected (empty : Bool) (p q a b : Nat) :
    serialPrefer true empty p q a b = false := by simp [serialPrefer]

theorem higher_priority_wins_both_orders (p q a b : Nat) (h : q < p) :
    serialPrefer false false p q a b = true ∧
    serialPrefer false false q p b a = false := by
  simp [serialPrefer, h, Nat.not_lt.mpr (Nat.le_of_lt h), Nat.ne_of_lt h]

theorem ready_then_answer_then_fresh (a b : Nat) :
    let ready := serialPriority true false false false
    let answer := serialPriority false true true true
    let fresh := serialPriority false false false false
    serialPrefer false false ready answer a b = true ∧
    serialPrefer false false answer ready b a = false ∧
    serialPrefer false false answer fresh b 0 = true ∧
    serialPrefer false false fresh answer 0 b = false := by
  simp [serialPriority, serialPrefer]

theorem equal_priority_preserves_order (p a b : Nat) :
    serialPrefer false false p p a b = true ↔ a < b := by simp [serialPrefer]

theorem fresh_displaces_failed (tried : Nat) (h : 0 < tried) :
    serialPrefer false false 0 0 0 tried = true :=
  (equal_priority_preserves_order 0 0 tried).mpr h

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
    (infra : infraFailure f.ci = true) (attempted : f.rerunAttempted = false) : shaAction f = .rerun := by
  simp [shaAction, present, unmerged, notMerging, clean, review, passed, current, infra, attempted]

theorem sha_exhausted_infra_retries (f : ShaFacts) (present : f.present = true)
    (unmerged : f.merged = false) (notMerging : f.merging = false) (clean : f.conflict = false)
    (review : f.reviewBlocked = false) (passed : f.reviewPassed = true) (current : f.current = true)
    (infra : infraFailure f.ci = true) (attempted : f.rerunAttempted = true) : shaAction f = .retry := by
  simp [shaAction, present, unmerged, notMerging, clean, review, passed, current, infra, attempted]

theorem sha_test_failure_retries_without_rerun (f : ShaFacts) (present : f.present = true)
    (unmerged : f.merged = false) (notMerging : f.merging = false) (clean : f.conflict = false)
    (review : f.reviewBlocked = false) (passed : f.reviewPassed = true) (current : f.current = true)
    (failed : testFailure f.ci = true) (ninja : infraFailure f.ci = false)
    (fresh : f.alreadyFailing = false) : shaAction f = .retry := by
  simp [shaAction, present, unmerged, notMerging, clean, review, passed, current, failed, ninja, fresh]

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

theorem uncertain_queue_wait_keeps_fence (merged : Bool) :
    releaseFence true merged .wait = false := by cases merged <;> rfl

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
  emit_fn mainEligible
  emit_fn carriedBy
  emit_fn commanderUnsettled
  emit_fn installDecision
  emit_fn installClear
  emit_fn needsMainInstall
  emit_fn serialParked
  emit_fn displacesCommander
  emit_fn manualClear
  emit_fn reviewReplay
  emit_fn serialEntry
  emit_fn serialLoad
  emit_fn serialTurn
  emit_fn serialPriority
  emit_fn serialPrefer
  emit_fn serialRelease
  emit_fn mainRed
  emit_fn infraFailure
  emit_fn testFailure
  emit_fn reviewBlocked
  emit_fn reviewPassed
  emit_fn rerunAllowed
  emit_fn conflictResumeAllowed
  emit_fn reviewAllowed
  emit_fn continueSilence
  emit_fn alternativeReview
  emit_type Facts
  emit_type Action "#[derive(serde::Serialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_fn serialAction
  emit_type ShaFacts
  emit_fn shaAction
  emit_type QueueFacts
  emit_fn action
  emit_fn queueAction
  emit_fn queueUnprotected
  emit_fn releaseFence

def rustSource : String := "// Generated from journal/spec/Landing.lean.\n" ++ rules.rust
end AcLanding
