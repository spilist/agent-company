import Lean
import Translate

namespace AcWorker

/-- A session's work is over once its sortie was reported or set waiting, or its turn ended with
nothing taken. -/
def over (taken reported rested : Bool) : Bool := reported || (rested && !taken)

theorem work_is_over_exactly_on_a_report_or_a_turn_that_took_nothing (taken reported rested : Bool) :
    over taken reported rested = true ↔ reported = true ∨ (rested = true ∧ taken = false) := by
  simp [over]

/-- What a pass knows of one worker session. `gone`: overlord lists no pane with the recorded id
whose process is the recorded shell or the agent that `enter` started; `matching`: that pane's
directory is the recorded one too; `marked`: the exit mark exists; `registered`: its grant is
recorded; `certain`: the pane shows an agent with a certain session id; `exited`: the exit status
is written; `resting`: the agent waits for input; `dirty`: the slot holds uncommitted work. -/
structure Facts where
  gone : Bool
  matching : Bool
  marked : Bool
  registered : Bool
  certain : Bool
  exited : Bool
  over : Bool
  resting : Bool
  dirty : Bool

/-- What one pass does for a session; `exit` writes the exit mark and then types the exit text. -/
inductive Act where
  | wait | register | exit | close | release | keep
  deriving Repr, DecidableEq

def act (f : Facts) : Act :=
  if f.gone then (if f.marked && !f.dirty then .release else .keep)
  else if !f.matching then .keep
  else if f.marked then .close
  else if !f.registered then (if f.exited then .keep else if f.certain then .register else .wait)
  else if !f.over then (if f.exited then .keep else .wait)
  else if f.exited || f.resting then .exit
  else .wait

theorem a_session_is_registered_exactly_when_its_matching_pane_shows_a_certain_running_agent
    (f : Facts) : act f = .register ↔ f.gone = false ∧ f.matching = true ∧ f.marked = false ∧
      f.registered = false ∧ f.exited = false ∧ f.certain = true := by
  obtain ⟨g, m, k, r, c, e, o, s, d⟩ := f
  cases g <;> cases m <;> cases k <;> cases r <;> cases c <;> cases e <;> cases o <;> cases s <;>
    cases d <;> simp [act]

theorem the_exit_is_marked_exactly_for_a_registered_matching_session_whose_work_is_over
    (f : Facts) : act f = .exit ↔ f.gone = false ∧ f.matching = true ∧ f.marked = false ∧
      f.registered = true ∧ f.over = true ∧ (f.exited = true ∨ f.resting = true) := by
  obtain ⟨g, m, k, r, c, e, o, s, d⟩ := f
  cases g <;> cases m <;> cases k <;> cases r <;> cases c <;> cases e <;> cases o <;> cases s <;>
    cases d <;> simp [act]

theorem a_pane_is_closed_exactly_when_it_matches_and_its_exit_is_marked (f : Facts) :
    act f = .close ↔ f.gone = false ∧ f.matching = true ∧ f.marked = true := by
  obtain ⟨g, m, k, r, c, e, o, s, d⟩ := f
  cases g <;> cases m <;> cases k <;> cases r <;> cases c <;> cases e <;> cases o <;> cases s <;>
    cases d <;> simp [act]

theorem a_slot_is_released_exactly_after_its_marked_pane_is_gone_with_no_uncommitted_work
    (f : Facts) : act f = .release ↔ f.gone = true ∧ f.marked = true ∧ f.dirty = false := by
  obtain ⟨g, m, k, r, c, e, o, s, d⟩ := f
  cases g <;> cases m <;> cases k <;> cases r <;> cases c <;> cases e <;> cases o <;> cases s <;>
    cases d <;> simp [act]

rust_module rules where
  emit_fn over
  emit_type Facts
  emit_type Act "#[derive(serde::Serialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_fn act

def rustSource : String := "// Generated from journal/spec/Worker.lean.\n" ++ rules.rust

end AcWorker
