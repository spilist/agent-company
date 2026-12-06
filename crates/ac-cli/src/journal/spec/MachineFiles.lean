import Lean

namespace AcMachineFiles

/-- Native credential and original-root descriptor adapters establish these facts. -/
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

def observe (reachable present stable : Bool) : Observation :=
  if !reachable then .unavailable
  else if !present then .missing
  else if !stable then .changed
  else .observed

/-- Token states describe metadata observations, not immutable-content proofs. -/
inductive ExpectedVersion where
  | absent | invalid | different | matching
  deriving Repr, DecidableEq, BEq

inductive Request where
  | metadata
  | content (version : ExpectedVersion)
  deriving Repr, DecidableEq, BEq

def requestAllowed : Request → Bool
  | .metadata | .content .matching => true
  | .content _ => false

def permitted (a : Access) (o : Observation) (r : Request) : Bool :=
  accessible a && (o == .observed && requestAllowed r)

def bytesReadable (a : Access) (o : Observation) : Request → Bool
  | .metadata => false
  | .content version => permitted a o (.content version)

theorem permitted_requires_every_access_fact (a : Access) (o : Observation) (r : Request)
    (h : permitted a o r = true) :
    a.authenticated = true ∧ a.exposedRoot = true ∧ a.allowedPath = true ∧
      a.confinedHandle = true ∧ a.supportedEntry = true := by
  simpa [accessible, Bool.and_eq_true, and_assoc] using
    (Bool.and_eq_true_iff.mp h).1

theorem unavailable_never_permitted (a : Access) (r : Request) (present stable : Bool) :
    permitted a (observe false present stable) r = false := by
  change (accessible a && (false && requestAllowed r)) = false
  simp

theorem missing_never_permitted (a : Access) (r : Request) (stable : Bool) :
    permitted a (observe true false stable) r = false := by
  change (accessible a && (false && requestAllowed r)) = false
  simp

theorem unstable_never_permitted (a : Access) (r : Request) :
    permitted a (observe true true false) r = false := by
  change (accessible a && (false && requestAllowed r)) = false
  simp

theorem metadata_never_returns_bytes (a : Access) (o : Observation) :
    bytesReadable a o .metadata = false := by rfl

theorem absent_token_denies_content (a : Access) (o : Observation) :
    bytesReadable a o (.content .absent) = false := by
  simp [bytesReadable, permitted, requestAllowed]

theorem malformed_token_denies_content (a : Access) (o : Observation) :
    bytesReadable a o (.content .invalid) = false := by
  simp [bytesReadable, permitted, requestAllowed]

theorem mismatched_token_denies_content (a : Access) (o : Observation) :
    bytesReadable a o (.content .different) = false := by
  simp [bytesReadable, permitted, requestAllowed]

theorem initial_metadata_witness :
    permitted ⟨true, true, true, true, true⟩ (observe true true true) .metadata = true := by
  decide

theorem matching_content_witness :
    bytesReadable ⟨true, true, true, true, true⟩ (observe true true true)
      (.content .matching) = true := by decide

/-- Absent includes closed, expired and old-epoch identities; only reserve mints a fresh ID. -/
inductive ViewState where
  | absent | reserved | active
  deriving Repr, DecidableEq, BEq

inductive ViewAction where
  | activate | renew | close
  deriving Repr, DecidableEq, BEq

/-- Existing-ID transitions are atomic; authentication and expiry remain adapter facts. -/
def viewStep : ViewState → ViewAction → Option ViewState
  | _, .close => some .absent
  | .reserved, .activate | .active, .activate | .active, .renew => some .active
  | _, _ => none

def viewAuthorizes : ViewState → Bool
  | .active => true
  | _ => false

theorem absent_cannot_activate : viewStep .absent .activate = none := by rfl
theorem absent_cannot_renew : viewStep .absent .renew = none := by rfl
theorem close_removes_authority (s : ViewState) : viewStep s .close = some .absent := by
  cases s <;> rfl
theorem absent_cookie_never_authorizes : viewAuthorizes .absent = false := by rfl
theorem reservation_never_authorizes : viewAuthorizes .reserved = false := by rfl
theorem activate_then_close :
    (viewStep .reserved .activate).bind (fun s => viewStep s .close) = some .absent := by rfl
theorem close_then_activate :
    (viewStep .reserved .close).bind (fun s => viewStep s .activate) = none := by rfl
theorem renew_then_close :
    (viewStep .active .renew).bind (fun s => viewStep s .close) = some .absent := by rfl
theorem close_then_renew :
    (viewStep .active .close).bind (fun s => viewStep s .renew) = none := by rfl
theorem activation_progress : viewStep .reserved .activate = some .active := by rfl

end AcMachineFiles
