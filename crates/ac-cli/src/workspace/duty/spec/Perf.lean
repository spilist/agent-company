import Lean

namespace AcDuty

/-- Compare against the previous install until an incident pins that baseline.
The pinned baseline survives pruning of the previous sample. -/
inductive SampleBasis where
  | missing | previous | pinned
  deriving DecidableEq, Repr

def sampleBasis (active previous : Bool) : SampleBasis :=
  if active then .pinned else if previous then .previous else .missing

theorem active_keeps_original_baseline (previous : Bool) :
    sampleBasis true previous = .pinned := by
  cases previous <;> decide

/-- An older opening without a recorded origin can only be acknowledged
if it already committed. Follow-up comments have a deterministic task ID. -/
inductive SampleDelivery where
  | acknowledge | retire | send
  deriving DecidableEq, Repr

def sampleDelivery (committed opening validOrigin : Bool) : SampleDelivery :=
  if committed then .acknowledge
  else if opening && !validOrigin then .retire
  else .send

theorem legacy_opening (committed : Bool) :
    sampleDelivery committed true false = (if committed then .acknowledge else .retire) := by
  cases committed <;> decide

def deferInvalid (installed slow : Bool) : Bool := installed && slow

def retainRetiredBaseline (activeMatches : Bool) : Bool := activeMatches

def samplePaused (paused configured transient : Bool) : Bool :=
  if transient then paused else !configured

def sampleLimit : Nat := 500

/-- The series is oldest first. Apply the count bound after age pruning. -/
def sampleStart (count : Nat) : Nat := count - sampleLimit

theorem keep_newest_samples (xs : List α) :
    (xs.drop (sampleStart xs.length)).length = min xs.length sampleLimit ∧
    ∀ i < xs.length, sampleStart xs.length ≤ i ↔ xs.length - i ≤ sampleLimit := by
  simp only [List.length_drop, sampleStart]
  constructor
  · omega
  · intro i hi; omega

def retryFull (count : Nat) : Bool := sampleLimit ≤ count

def retryFrozen (overflow replay : Bool) : Bool := overflow && !replay

theorem overflow_blocks_new_classification : retryFrozen true false = true := by decide

theorem retry_full_at_limit : retryFull sampleLimit = true := by simp [retryFull]

theorem transient_keeps_pause (paused configured : Bool) : samplePaused paused configured true = paused := by
  cases paused <;> cases configured <;> decide

theorem retired_active_is_retained : retainRetiredBaseline true = true := by decide

theorem no_uninstalled_deferral (slow : Bool) : deferInvalid false slow = false := by
  cases slow <;> decide

/-- Only a measured install can supply recovery evidence. -/
inductive SampleAction where
  | skip | openWork | evidence | recover
  deriving DecidableEq, Repr

def sampleAction (configured active measured confirmed slow : Bool) : SampleAction :=
  if !measured then .skip
  else if active then
    if !confirmed then .skip
    else if slow then (if configured then .evidence else .skip) else .recover
  else if confirmed && slow && configured then .openWork else .skip

theorem repeated_delay (active : Bool) :
  sampleAction true active true true true = (if active then .evidence else .openWork) := by
  cases active <;> decide

theorem no_sample_no_recovery (configured active confirmed slow : Bool) :
  sampleAction configured active false confirmed slow = .skip := by
  cases configured <;> cases active <;> cases confirmed <;> cases slow <;> decide

theorem unset_only_finishes_active (active measured confirmed slow : Bool) :
  sampleAction false active measured confirmed slow =
    (if active && measured && confirmed && !slow then .recover else .skip) := by
  cases active <;> cases measured <;> cases confirmed <;> cases slow <;> decide

theorem single_candidate_does_not_open (configured : Bool) :
  sampleAction configured false true false true = .skip := by
  cases configured <;> decide

theorem confirmed_probation_does_not_open (configured : Bool) :
  sampleAction configured false true true false = .skip := by
  cases configured <;> decide

/-- A budget state is unknown (0), healthy (1), warning (2) or abnormal (3). -/
def budgetStep (level : Nat) (valid over warning healthy : Bool) : Nat :=
  if !valid then level
  else if over then 3
  else if healthy then 1
  else if warning && !(level == 3) then 2
  else level

theorem missing_budget_samples_keep_state (level : Nat) (over warning healthy : Bool) :
    budgetStep level false over warning healthy = level := by
  cases over <;> cases warning <;> cases healthy <;> rfl

theorem abnormal_does_not_clear_above_half : budgetStep 3 true false true false = 3 := by decide

end AcDuty
