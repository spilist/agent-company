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

def repairOffer (count : Nat) (fresh exact : Bool) : Bool :=
  count ≥ 2 && fresh && exact

theorem repair_offer_iff (n : Nat) (f e : Bool) :
    repairOffer n f e = true ↔ n ≥ 2 ∧ f = true ∧ e = true := by
  simp [repairOffer, and_assoc]

def repairResume (matched installed fenced changed : Bool) : Bool :=
  matched && installed && fenced && changed

theorem repair_resume_iff (m i f d : Bool) :
    repairResume m i f d = true ↔
    m = true ∧ i = true ∧ f = true ∧ d = true := by
  simp [repairResume, and_assoc]

def repairTrigger (diagnosed retry reserved : Bool) : Bool :=
  !diagnosed || (retry && !reserved)

theorem repaired_report_cannot_restart (reserved : Bool) :
    repairTrigger true false reserved = false := by simp [repairTrigger]

def serialStanding (repair shared fenced waiting : Bool) : Option String :=
  if repair then some (if shared then "Waiting for shared repair" else "Repair needed")
  else if fenced then some "Check merge and installation"
  else if waiting then some "Waiting for publication"
  else none

theorem publication_wait_excludes_repair_and_installation (r s f w : Bool) :
    serialStanding r s f w = some "Waiting for publication" ↔
    r = false ∧ f = false ∧ w = true := by
  cases r <;> cases s <;> cases f <;> cases w <;> decide

end AcLanding
