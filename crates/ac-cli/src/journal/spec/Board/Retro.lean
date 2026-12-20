import Board.Work

namespace AcBoard
open AcJournal (Phase)

/-- A daily post consumes its KST day. Other intervals retain an elapsed minimum.
Separate this from the clock check so both sample products fit the translation bound. -/
def retroInterval (lastEnd now midnight periodSecs : Nat) : Bool :=
  if periodSecs == 86400 then lastEnd < midnight
  else periodSecs ≤ now && lastEnd ≤ now - periodSecs

/-- The configured time is a floor even when an interval has elapsed. -/
def retroDue (lastEnd install now scheduled : Nat) (elapsed : Bool) : Bool :=
  scheduled ≤ now &&
    (if lastEnd == 0 then 0 < install && install < scheduled else elapsed)

theorem first_retro_after_install (install now scheduled : Nat) (elapsed : Bool) :
    retroDue 0 install now scheduled elapsed = true ↔
      scheduled ≤ now ∧ 0 < install ∧ install < scheduled := by
  simp [retroDue]

theorem daily_retro_once_per_day (lastEnd install now midnight scheduled : Nat)
    (posted : lastEnd ≠ 0) :
    retroDue lastEnd install now scheduled (retroInterval lastEnd now midnight 86400) = true ↔
      scheduled ≤ now ∧ lastEnd < midnight := by
  simp [retroDue, retroInterval, posted]

theorem other_retros_keep_interval (lastEnd install now midnight scheduled period : Nat)
    (posted : lastEnd ≠ 0) (other : period ≠ 86400) :
    retroDue lastEnd install now scheduled (retroInterval lastEnd now midnight period) = true ↔
      scheduled ≤ now ∧ lastEnd + period ≤ now := by
  simp [retroDue, retroInterval, posted, other]
  omega

/-- Follow directly linked work until it ends, showing an acceptance once. -/
def retroAction (phase : Phase) (freshAcceptance : Bool) : Bool :=
  !finished phase || (phase == .accepted && freshAcceptance)

theorem retro_action_exactly_when_open_or_newly_accepted (phase : Phase) (fresh : Bool) :
    retroAction phase fresh = true ↔
    phase = .ready ∨ phase = .running ∨ phase = .waiting ∨ phase = .reported ∨
      (phase = .accepted ∧ fresh = true) := by
  cases phase <;> cases fresh <;> decide

end AcBoard
