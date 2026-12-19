import Board.Work

/-! Whether a retro lists finished work again. Emitted from `Board.lean`. -/
namespace AcBoard
open AcJournal (Phase)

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
