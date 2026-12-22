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

/-- Whether the problem occurred less, from how often it occurred and how many chances it had, before
and after the change. Both sides need three chances, and the later count must be at least three below
and at most half of what the earlier rate predicts for the later chances, so neither a spell too short
to tell nor ordinary variation in a large count passes.
The translation has no products, so the caller compares both counts over the same chances:
`later` is `after * beforeChances` and `predicted` is `before * afterChances`. -/
def fewer (beforeChances afterChances later predicted : Nat) : Bool :=
  3 ≤ beforeChances && 3 ≤ afterChances && later ≤ predicted &&
    later ≤ predicted - later &&
    beforeChances + beforeChances + beforeChances ≤ predicted - later

theorem fewer_exactly_when_three_fewer_and_at_most_half_over_enough_chances
    (before beforeChances after afterChances : Nat) :
    fewer beforeChances afterChances (after * beforeChances) (before * afterChances) = true ↔
      3 ≤ beforeChances ∧ 3 ≤ afterChances ∧
        (after + 3) * beforeChances ≤ before * afterChances ∧
        2 * (after * beforeChances) ≤ before * afterChances := by
  simp only [fewer, Bool.and_eq_true, decide_eq_true_eq, Nat.add_mul]
  omega

example : fewer 12 10 (1 * 12) (9 * 10) = true := by decide
example : fewer 7 2 (0 * 7) (1 * 2) = false := by decide
example : fewer 10 10 (8 * 10) (9 * 10) = false := by decide
example : fewer 10 10 (0 * 10) (0 * 10) = false := by decide
example : fewer 300 300 (87 * 300) (90 * 300) = false := by decide
example : fewer 2000 2000 (997 * 2000) (1000 * 2000) = false := by decide
example : fewer 300 300 (45 * 300) (90 * 300) = true := by decide
example : fewer 300 300 (46 * 300) (90 * 300) = false := by decide

/-- How a claim reads. An improvement needs counts showing fewer occurrences (`counted`), else its
effect stays unobserved, and a retro after the first one that listed the acceptance, posted before
the claim (`compared`), else it reads as no chance yet. -/
def effectSeen (claimed : Effect) (compared counted : Bool) : Effect :=
  match claimed with
  | .improved => if counted then (if compared then .improved else .notYet) else .unobserved
  | other => other

theorem an_improvement_needs_counts_and_a_comparison (claimed : Effect) (compared counted : Bool) :
    effectSeen claimed compared counted = .improved ↔
      claimed = .improved ∧ compared = true ∧ counted = true := by
  cases claimed <;> cases compared <;> cases counted <;> simp [effectSeen]

theorem any_other_claim_is_read_as_made (claimed : Effect) (compared counted : Bool)
    (h : claimed ≠ .improved) : effectSeen claimed compared counted = claimed := by
  cases claimed <;> simp_all [effectSeen]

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
