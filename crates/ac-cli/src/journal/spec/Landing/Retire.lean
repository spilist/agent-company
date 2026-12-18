namespace AcLanding




inductive Retirement where
  | close | queued | kept | left | unknown
  deriving DecidableEq, Repr


def retirement (identified : Bool) (onMain : Option Bool) (held current finished : Bool) : Retirement :=
  if !identified then .unknown
  else match onMain with
    | none => .unknown
    | some true => if held then .queued else .close
    | some false => if current then .queued else if finished then .left else .kept

theorem retirement_closes_exactly (identified : Bool) (onMain : Option Bool) (held current finished : Bool) :
    retirement identified onMain held current finished = .close ↔
      identified = true ∧ onMain = some true ∧ held = false := by
  cases identified <;> rcases onMain with _ | on <;> try cases on
  all_goals cases held <;> cases current <;> cases finished <;> simp [retirement]

theorem unmerged_is_never_closed (identified : Bool) (onMain : Option Bool) (held current finished : Bool)
    (h : onMain ≠ some true) : retirement identified onMain held current finished ≠ .close := by
  intro closed
  exact h ((retirement_closes_exactly identified onMain held current finished).mp closed).2.1

theorem left_needs_a_finished_task (identified : Bool) (onMain : Option Bool) (held current finished : Bool) :
    retirement identified onMain held current finished = .left ↔
      identified = true ∧ onMain = some false ∧ current = false ∧ finished = true := by
  cases identified <;> rcases onMain with _ | on <;> try cases on
  all_goals cases held <;> cases current <;> cases finished <;> simp [retirement]

theorem held_is_never_closed (identified : Bool) (onMain : Option Bool) (current finished : Bool) :
    retirement identified onMain true current finished ≠ .close := by
  intro closed
  simpa using ((retirement_closes_exactly identified onMain true current finished).mp closed).2.2


def retirementDue (changed hold installing red : Bool) : Bool := changed && !hold && !installing && !red

theorem retirement_waits_for_the_landing (changed hold installing red : Bool) :
    retirementDue changed hold installing red = true ↔
      changed = true ∧ hold = false ∧ installing = false ∧ red = false := by
  cases changed <;> cases hold <;> cases installing <;> cases red <;> simp [retirementDue]

end AcLanding
