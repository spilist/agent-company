import Lean

namespace AcDuty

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

/-- A budget state is unknown (0), healthy (1), warning (2) or abnormal (3). Abnormal ends only when
every compared reading is back under the budget. -/
def budgetStep (level : Nat) (valid over under warning healthy : Bool) : Nat :=
  if !valid then level
  else if over then 3
  else if healthy then 1
  else if level == 3 then (if under then 2 else 3)
  else if warning then 2
  else level

theorem missing_budget_samples_keep_state (level : Nat) (over under warning healthy : Bool) :
    budgetStep level false over under warning healthy = level := by
  cases over <;> cases under <;> cases warning <;> cases healthy <;> rfl

theorem abnormal_ends_exactly_when_under_budget (under warning : Bool) :
    budgetStep 3 true false under warning false = (if under then 2 else 3) := by
  cases under <;> cases warning <;> decide

end AcDuty
