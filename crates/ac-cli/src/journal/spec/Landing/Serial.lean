namespace AcLanding

def serialEntry (gatePassed unique : Bool) (mode : Option String) : Bool :=
  gatePassed && unique && (mode == some "routine" || mode == some "decision")

theorem serial_entry_iff (passed unique : Bool) (mode : Option String) :
    serialEntry passed unique mode = true ↔
      passed = true ∧ unique = true ∧ (mode = some "routine" ∨ mode = some "decision") := by
  simp [serialEntry, and_assoc]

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

/-- A publication lane is claimed only below the limit: two, or one when the operator asks for a
single lane. A stale decision re-enters one at a time, counting one still being checked. -/
def serialRoom (single reentry reentering : Bool) (held : Nat) : Bool :=
  held < (if single then 1 else 2) && !(reentry && reentering)

theorem claims_stay_within_two_lanes (single reentry reentering : Bool) (held : Nat)
    (room : serialRoom single reentry reentering held = true) :
    held + 1 ≤ 2 ∧ (single = true → held = 0) ∧ (reentry = true → reentering = false) := by
  cases single <;> cases reentry <;> cases reentering <;> simp_all [serialRoom] <;> omega

theorem one_failure_leaves_a_lane (reentering : Bool) :
    serialRoom false false reentering 1 = true := by cases reentering <;> decide

/-- Only a completed, stable external review with no main decision on it may yield its lane.
A first review also keeps the lane when a decision names other evidence. -/
def serialReviewWait (external absent stable current mergeable noHold : Bool) : Bool :=
  external && absent && stable && current && mergeable && noHold

theorem serial_review_wait_requires_evidence (e a s c m h : Bool) :
    serialReviewWait e a s c m h = true ↔
      e = true ∧ a = true ∧ s = true ∧ c = true ∧ m = true ∧ h = true := by
  cases e <;> cases a <;> cases s <;> cases c <;> cases m <;> cases h <;> decide

end AcLanding
