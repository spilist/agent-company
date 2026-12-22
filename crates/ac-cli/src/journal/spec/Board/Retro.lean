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

/-- What the retro conversation recorded, after the acceptance, about whether the problem the work
addressed came back: nothing yet, an improvement, a recurrence, no chance to compare yet, or an
explicit stop. -/
inductive Effect where
  | unobserved | improved | recurred | notYet | stopped
  deriving Repr, DecidableEq

/-- An improvement counts only when a retro after the first one that listed the acceptance was
posted before the claim (`compared`), so the first look never settles it; an unproven one reads as no chance yet. -/
def effectSeen (claimed : Effect) (compared : Bool) : Effect :=
  if compared then claimed else match claimed with | .improved => .notYet | other => other

theorem an_improvement_needs_a_comparison_after_the_first_look (claimed : Effect) :
    effectSeen claimed false = .improved → False := by
  cases claimed <;> simp [effectSeen]

theorem a_compared_claim_is_read_as_made (claimed : Effect) :
    effectSeen claimed true = claimed := by
  cases claimed <;> simp [effectSeen]

/-- Whether the effect still needs a comparison; an acceptance of the measure is not one. -/
def effectOpen : Effect → Bool
  | .unobserved => true | .recurred => true | .notYet => true
  | .improved => false | .stopped => false

/-- Follow directly linked work until it ends, and after an acceptance until its effect is
observed as improved or stopped; a fresh acceptance is always shown once. -/
def retroAction (phase : Phase) (freshAcceptance : Bool) (effect : Effect) : Bool :=
  !finished phase || (phase == .accepted && (freshAcceptance || effectOpen effect))

theorem retro_action_exactly_when_open_or_accepted_without_a_closed_effect
    (phase : Phase) (fresh : Bool) (effect : Effect) :
    retroAction phase fresh effect = true ↔
    phase = .ready ∨ phase = .running ∨ phase = .waiting ∨ phase = .reported ∨
      (phase = .accepted ∧ (fresh = true ∨ effect = .unobserved ∨ effect = .recurred ∨
        effect = .notYet)) := by
  cases phase <;> cases fresh <;> cases effect <;> decide

theorem an_accepted_work_stays_until_improved_or_stopped (effect : Effect) :
    retroAction .accepted false effect = true ↔ effect ≠ .improved ∧ effect ≠ .stopped := by
  cases effect <;> decide

theorem an_acceptance_alone_never_closes_the_effect :
    effectOpen .unobserved = true := by decide

end AcBoard
