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
  | open | wait | retry | merge | enqueue | update | install | done
  deriving Repr, DecidableEq

/-- CI facts refer to the observed current base and the exact report head. -/
def action (f : Facts) : Action :=
  if !f.present then .open
  else if !f.matching then .wait
  else if f.merged then (if f.installed then .done else .install)
  else if f.failed then .retry
  else if f.tested then .merge
  else .wait

/-- SHA rounds are eligible only when a successful update recorded the same head and base
as the current observation. CI is attributed to that recorded head by the adapter. -/
structure ShaFacts where
  present : Bool
  merged : Bool
  installed : Bool
  merging : Bool
  updateRejected : Bool
  conflict : Bool
  updated : Bool
  updating : Bool
  current : Bool
  ci : Option String

def shaAction (f : ShaFacts) : Action :=
  if !f.present then .open
  else if f.merged then (if f.installed then .done else .install)
  else if f.merging then .wait
  else if f.updateRejected || f.conflict then .retry
  else if f.updating then .wait
  else if !f.updated || !f.current then .update
  else if f.ci == some "failure" || f.ci == some "cancelled" then .retry
  else if f.ci == some "success" then .merge
  else .wait

theorem sha_merge_requires_current_success (f : ShaFacts) (h : shaAction f = .merge) :
    f.present = true ∧ f.merged = false ∧ f.merging = false ∧ f.updateRejected = false ∧
      f.conflict = false ∧ f.updating = false ∧ f.updated = true ∧ f.current = true ∧ f.ci = some "success" := by
  simp only [shaAction] at h
  split at h <;> simp_all
  split at h <;> simp_all
  split at h <;> simp_all
  split at h <;> simp_all
  split at h <;> simp_all
  split at h <;> simp_all
  split at h <;> simp_all
  split at h <;> simp_all

theorem sha_changed_round_updates (f : ShaFacts) (present : f.present = true)
    (unmerged : f.merged = false) (notMerging : f.merging = false) (accepted : f.updateRejected = false)
    (clean : f.conflict = false) (idle : f.updating = false) (stale : f.current = false) : shaAction f = .update := by
  simp [shaAction, present, unmerged, notMerging, accepted, clean, idle, stale]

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
  emit_type Facts
  emit_type Action "#[derive(serde::Serialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_type ShaFacts
  emit_fn shaAction
  emit_type QueueFacts
  emit_fn action
  emit_fn queueAction
  emit_fn queueUnprotected
  emit_fn releaseFence

def rustSource : String := "// Generated from journal/spec/Landing.lean.\n" ++ rules.rust
end AcLanding
