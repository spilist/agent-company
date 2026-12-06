import Lean

namespace AcMachineFiles

/-- Proposed decision facts; native credential and descriptor adapters establish them. -/
structure Access where
  authenticated : Bool
  exposedRoot : Bool
  allowedPath : Bool
  confinedHandle : Bool
  supportedEntry : Bool
  deriving Repr, DecidableEq, BEq

def accessible (a : Access) : Bool :=
  a.authenticated && a.exposedRoot && a.allowedPath && a.confinedHandle && a.supportedEntry

inductive Observation where
  | unavailable | missing | changed | observed
  deriving Repr, DecidableEq, BEq

/-- Matching describes an observation token, not an immutable-content proof. -/
def observe (reachable present stable expected sameVersion : Bool) : Observation :=
  if !reachable then .unavailable
  else if !present then .missing
  else if !stable || (expected && !sameVersion) then .changed
  else .observed

def readable (a : Access) (observation : Observation) : Bool :=
  accessible a && observation == .observed

theorem readable_requires_every_access_fact (a : Access) (o : Observation)
    (h : readable a o = true) :
    a.authenticated = true ∧ a.exposedRoot = true ∧ a.allowedPath = true ∧
      a.confinedHandle = true ∧ a.supportedEntry = true := by
  simpa [readable, accessible, Bool.and_eq_true, and_assoc] using
    (Bool.and_eq_true_iff.mp h).1

theorem unavailable_never_readable (a : Access) (present stable expected sameVersion : Bool) :
    readable a (observe false present stable expected sameVersion) = false := by
  change (accessible a && false) = false
  simp

theorem missing_never_readable (a : Access) (stable expected sameVersion : Bool) :
    readable a (observe true false stable expected sameVersion) = false := by
  change (accessible a && false) = false
  simp

theorem unstable_never_readable (a : Access) (expected sameVersion : Bool) :
    readable a (observe true true false expected sameVersion) = false := by
  change (accessible a && false) = false
  simp

theorem changed_version_never_readable (a : Access) :
    readable a (observe true true true true false) = false := by
  change (accessible a && false) = false
  simp

theorem initial_observation_witness :
    readable ⟨true, true, true, true, true⟩ (observe true true true false false) = true := by
  decide

theorem matching_observation_witness :
    readable ⟨true, true, true, true, true⟩ (observe true true true true true) = true := by
  decide

end AcMachineFiles
