import Lean
import Translate

namespace AcLanding

/-- One observation of a report's pull request. A matching observation ties its head to the
reported commit. A tested observation ties successful CI to that head and the current base. -/
structure Facts where
  present : Bool
  matching : Bool
  failed : Bool
  tested : Bool
  merged : Bool
  installed : Bool
  deriving Repr, DecidableEq

inductive Action where
  | open | wait | retry | merge | install | done
  deriving Repr, DecidableEq

/-- Never merge unknown, stale, or failed CI; installation follows a confirmed merge. -/
def action (f : Facts) : Action :=
  if !f.present then .open
  else if !f.matching then .wait
  else if f.merged then (if f.installed then .done else .install)
  else if f.failed then .retry
  else if f.tested then .merge
  else .wait

theorem merge_requires_matching_success (f : Facts) (h : action f = .merge) :
    f.present = true ∧ f.matching = true ∧ f.failed = false ∧ f.tested = true ∧ f.merged = false := by
  obtain ⟨e, m, f, t, g, i⟩ := f
  cases e <;> cases m <;> cases f <;> cases t <;> cases g <;> cases i <;> simp_all [action]

theorem install_requires_confirmed_merge (f : Facts) (h : action f = .install) :
    f.present = true ∧ f.matching = true ∧ f.merged = true ∧ f.installed = false := by
  obtain ⟨e, m, f, t, g, i⟩ := f
  cases e <;> cases m <;> cases f <;> cases t <;> cases g <;> cases i <;> simp_all [action]

rust_module rules where
  emit_type Facts
  emit_type Action "#[derive(serde::Serialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_fn action

def rustSource : String := "// Generated from journal/spec/Landing.lean.\n" ++ rules.rust
end AcLanding
