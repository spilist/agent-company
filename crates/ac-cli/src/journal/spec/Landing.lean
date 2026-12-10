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

structure Facts where
  present : Bool
  matching : Bool
  failed : Bool
  tested : Bool
  merged : Bool
  installed : Bool
  deriving Repr, DecidableEq

inductive Action where
  | open | wait | retry | merge | enqueue | install | done
  deriving Repr, DecidableEq

/-- CI facts refer to the observed current base and the exact report head. -/
def action (f : Facts) : Action :=
  if !f.present then .open
  else if !f.matching then .wait
  else if f.merged then (if f.installed then .done else .install)
  else if f.failed then .retry
  else if f.tested then .merge
  else .wait

/-- Queue policy qualification is an observation of the protected remote configuration. -/
structure QueueFacts where
  present : Bool
  policy : Bool
  matching : Bool
  attempted : Bool
  merged : Bool
  verified : Bool
  installed : Bool

/-- The timeline adapter extracts exact entry identity and ordered event facts. A removal is
attributed to this attempt only after observing its confirmed entry and a later removal. -/
structure QueueEvents where
  merged : Bool
  mergedIdKnown : Bool
  currentEntry : Bool
  attempted : Bool
  confirmedEntryObserved : Bool
  baselineKnown : Bool
  newerRemoval : Bool
  conflicting : Bool

def queueEventState (e : QueueEvents) : Option String :=
  if e.merged then (if e.mergedIdKnown then some "merged" else none)
  else if e.currentEntry then some "queued"
  else if (e.attempted && e.confirmedEntryObserved && e.baselineKnown && e.newerRemoval) ||
      (!e.attempted && e.conflicting) then some "failed"
  else if !e.attempted then some "unqueued"
  else none

theorem attempted_without_confirmation_has_no_attributed_removal (e : QueueEvents)
    (notMerged : e.merged = false) (notCurrent : e.currentEntry = false)
    (attempted : e.attempted = true) (unconfirmed : e.confirmedEntryObserved = false) :
    queueEventState e = none := by simp [queueEventState, notMerged, notCurrent, attempted, unconfirmed]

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

/-- The transport supplies raw policy values; missing or malformed fields never qualify. -/
def queueSettings (grouping method : Option String) (minEntries maxEntries : Option Nat) : Bool :=
  grouping == some "ALLGREEN" && method == some "MERGE" &&
    minEntries == some 1 && maxEntries == some 1

def qualifiedPolicy (valid : Bool) (queueCount : Nat) (active noBypass settings required : Bool) : Bool :=
  valid && queueCount == 1 && active && noBypass && settings && required

def contextValid (context : String) : Bool := !(context == "")

def matchesCheck (requiredContext : String) (requiredApp : Option Nat)
    (context : String) (app : Option Nat) : Bool :=
  requiredContext == context && (requiredApp.isNone || requiredApp == app)

def successfulCheck (legacy : Bool) (state conclusion : Option String) : Bool :=
  if legacy then state == some "success"
  else state == some "completed" && conclusion == some "success"

inductive RowResult where
  | unrelated | passed | failed
  deriving Repr, DecidableEq

def rowResult (matched success : Bool) : RowResult :=
  if !matched then .unrelated else if success then .passed else .failed

def requiredCheckPasses (rows : List RowResult) : Bool :=
  !(rows.all (fun row => !(row == .passed))) && rows.all (fun row => !(row == .failed))

def allChecksPass (checks : List Bool) : Bool := !checks.isEmpty && checks.all (fun ok => ok)

theorem no_checks_cannot_authorize : allChecksPass [] = false := by rfl

theorem no_rows_cannot_satisfy_check : requiredCheckPasses [] = false := by rfl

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

theorem unqualified_policy_cannot_authorize (count : Nat) (active noBypass settings required : Bool) :
    qualifiedPolicy false count active noBypass settings required = false := by simp [qualifiedPolicy]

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
  emit_type Facts
  emit_type Action "#[derive(serde::Serialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_type QueueFacts
  emit_type QueueEvents
  emit_fn queueEventState
  emit_fn action
  emit_fn queueAction
  emit_fn queueUnprotected
  emit_fn releaseFence
  emit_fn queueSettings
  emit_fn qualifiedPolicy
  emit_fn contextValid
  emit_fn matchesCheck
  emit_fn successfulCheck
  emit_type RowResult
  emit_fn rowResult
  emit_fn requiredCheckPasses
  emit_fn allChecksPass

def rustSource : String := "// Generated from journal/spec/Landing.lean.\n" ++ rules.rust
end AcLanding
