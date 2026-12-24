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

/-- How long a reading stays recent enough to confirm a healthy budget. -/
def staleSeconds : Nat := 172800

def healthyAge (age : Option Nat) : Bool :=
  match age with
  | none => false
  | some n => n ≤ staleSeconds

theorem healthy_requires_age_within_the_interval (age : Option Nat) :
    healthyAge age = true ↔ ∃ n, age = some n ∧ n ≤ staleSeconds := by
  cases age with
  | none => simp [healthyAge]
  | some n =>
    constructor
    · intro h; exact ⟨n, rfl, of_decide_eq_true h⟩
    · intro ⟨m, same, h⟩; cases same; exact decide_eq_true h

inductive PerfLevel where
  | unknown | ok | warning | attention
  deriving DecidableEq, Repr

def PerfLevel.stored : PerfLevel → String
  | .unknown => "unknown" | .ok => "ok" | .warning => "warning" | .attention => "attention"

/-- Both measurements must confirm health, and any warning or breach takes precedence. -/
def aggregateLevel (latency size : Nat) (latencyFresh sizeFresh : Bool) : PerfLevel :=
  if latency == 3 || size == 3 then .attention
  else if latency == 2 || size == 2 then .warning
  else if latency == 1 && size == 1 && latencyFresh && sizeFresh then .ok
  else .unknown

theorem a_breach_is_attention (latency size : Nat) (lf sf : Bool) (breach : latency == 3 || size == 3) :
    aggregateLevel latency size lf sf = .attention := by
  simp [aggregateLevel, breach]

theorem only_fresh_healthy_levels_are_ok (latency size : Nat) (lf sf : Bool) :
    aggregateLevel latency size lf sf = .ok ↔
      (latency == 1 && size == 1 && lf && sf) = true := by
  unfold aggregateLevel
  grind

def staleAge (age : Option Nat) : Bool :=
  match age with
  | none => false
  | some n => staleSeconds < n

theorem stale_age_iff (age : Option Nat) :
    staleAge age = true ↔ ∃ n, age = some n ∧ staleSeconds < n := by
  cases age with
  | none => simp [staleAge]
  | some n =>
    constructor
    · intro h; exact ⟨n, rfl, of_decide_eq_true h⟩
    · intro ⟨m, same, h⟩; cases same; exact decide_eq_true h

def stale (first compressed : Option Nat) : Bool :=
  staleAge first || staleAge compressed

theorem stale_iff (first compressed : Option Nat) :
    stale first compressed = true ↔
      (∃ n, first = some n ∧ staleSeconds < n) ∨
      (∃ n, compressed = some n ∧ staleSeconds < n) := by
  simp [stale, stale_age_iff, Bool.or_eq_true]

end AcDuty
