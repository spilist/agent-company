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

def sampleAction (configured active measured slow : Bool) : SampleAction :=
  if !measured || (!configured && slow) then .skip
  else if active then if slow then .evidence else .recover
  else if slow then .openWork else .skip

/-- Contention is a slow sample whose phases all grew alike. Count it only after it persists. -/
def contentionLimit : Nat := 3

def sampleAlarm (slow contention : Bool) (streak : Nat) : Bool :=
  slow && (!contention || contentionLimit ≤ streak + 1)

theorem quiet_without_slow (contention : Bool) (streak : Nat) :
    sampleAlarm false contention streak = false := by
  cases contention <;> simp [sampleAlarm]

theorem first_contention_is_quiet : sampleAlarm true true 0 = false := by decide

theorem persistent_contention_alarms : sampleAlarm true true 2 = true := by decide

theorem regression_shape_alarms (streak : Nat) : sampleAlarm true false streak = true := by
  simp [sampleAlarm]

theorem repeated_delay (active : Bool) :
    sampleAction true active true true = (if active then .evidence else .openWork) := by
  cases active <;> decide

theorem no_sample_no_recovery (configured active slow : Bool) :
    sampleAction configured active false slow = .skip := by
  cases configured <;> cases active <;> cases slow <;> decide

theorem unset_only_finishes_active (active measured slow : Bool) :
    sampleAction false active measured slow =
      (if active && measured && !slow then .recover else .skip) := by
  cases active <;> cases measured <;> cases slow <;> decide

end AcDuty
