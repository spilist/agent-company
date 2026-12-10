import Lean
import Translate

namespace AcRotation

/-- A machine's configured CLI and whether its account has a usable quota observation. -/
structure Candidate where
  id : String
  enabled : Bool
  available : Bool
  deriving Repr, DecidableEq

/-- A candidate is eligible only if the operator enabled it, quota is known positive,
and the observed login and launcher capability match. -/
def eligible (enabled quota login : Bool) : Bool := enabled && quota && login

theorem only_enabled_with_quota_and_matching_login_is_eligible (enabled quota login : Bool) :
    eligible enabled quota login = true ↔ enabled = true ∧ quota = true ∧ login = true := by
  cases enabled <;> cases quota <;> cases login <;> decide

/-- One traversal keeps the first eligible candidate and the first after the cursor. -/
structure Walk where
  passed : Bool
  first : Option String
  after : Option String
  deriving Repr, DecidableEq

def step (last : Option String) (state : Walk) (candidate : Candidate) : Walk :=
  { passed := state.passed || some candidate.id == last
    first := if candidate.enabled && candidate.available && state.first == none then some candidate.id else state.first
    after := if state.passed && candidate.enabled && candidate.available && state.after == none then some candidate.id else state.after }

def finish (result : Walk) : Option String :=
  match result.after with
  | some id => some id
  | none => result.first

/-- Start immediately after the previous selection, wrapping to the first eligible candidate. -/
def choose (last : Option String) (candidates : List Candidate) : Option String :=
  finish (candidates.foldl (fun state candidate =>
    { passed := state.passed || some candidate.id == last
      first := if candidate.enabled && candidate.available && state.first == none then some candidate.id else state.first
      after := if state.passed && candidate.enabled && candidate.available && state.after == none then some candidate.id else state.after })
    { passed := false, first := none, after := none })

theorem disabled_candidate_cannot_fill_an_empty_walk (last : Option String) (c : Candidate)
    (disabled : c.enabled = false) :
    (step last ⟨false, none, none⟩ c).first = none ∧
    (step last ⟨false, none, none⟩ c).after = none := by simp [step, disabled]

theorem no_candidates_yields_no_selection (last : Option String) : choose last [] = none := by
  simp [choose, finish]


theorem disabled_singleton_is_not_selected (last : Option String) (c : Candidate)
    (disabled : c.enabled = false) : choose last [c] = none := by
  simp [choose, finish, disabled]

theorem eligible_singleton_is_selected (last : Option String) (c : Candidate)
    (enabled : c.enabled = true) (available : c.available = true) :
    choose last [c] = some c.id := by
  simp [choose, finish, enabled, available]

theorem rotation_advances_from_first_to_second (a b : String) :
    choose (some a) [⟨a, true, true⟩, ⟨b, true, true⟩] = some b := by
  simp [choose, finish]

theorem rotation_wraps_from_second_to_first (a b : String) (distinct : a ≠ b) :
    choose (some b) [⟨a, true, true⟩, ⟨b, true, true⟩] = some a := by
  simp [choose, finish, distinct]

rust_module rules where
  emit_type Candidate
  emit_fn eligible
  emit_type Walk
  emit_fn step
  emit_fn finish
  emit_fn choose

def rustSource : String := "// Generated from journal/spec/Rotation.lean.\n" ++ rules.rust
end AcRotation
