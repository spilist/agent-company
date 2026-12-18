namespace AcLanding

/-! What the queue does with one open integration pull request once its source may be on main. -/

/-- `close` retires the pull request, `queued` leaves it to the queue's own waits, `kept` leaves it
open for work that may still land, `left` leaves it for main and `unknown` decides nothing. -/
inductive Retirement where
  | close | queued | kept | left | unknown
  deriving DecidableEq, Repr

/-- `identified`: a report of this store, its base and the rebuilt integration all match the head.
`onMain`: whether the source commit is an ancestor of the fetched main, when Git could tell.
`held`: the report is the latest of an unfinished task and the queue has not installed it, or
a fence or a merge hold names it. It is held whatever its ancestry, because the queue never
reopens a closed integration.
`current`: the report is its task's delivered report and still a candidate of the queue.
`finished`: the task was accepted or cancelled, so nothing more will land for it. -/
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

/-- The sweep reads the provider only after main or the queue changed, and never beside a merge
hold, an installation or a red main. -/
def retirementDue (changed hold installing red : Bool) : Bool := changed && !hold && !installing && !red

theorem retirement_waits_for_the_landing (changed hold installing red : Bool) :
    retirementDue changed hold installing red = true ↔
      changed = true ∧ hold = false ∧ installing = false ∧ red = false := by
  cases changed <;> cases hold <;> cases installing <;> cases red <;> simp [retirementDue]

end AcLanding
