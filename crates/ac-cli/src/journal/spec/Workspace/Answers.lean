import Lean

namespace AcWorkspace

/-- Main interprets prose. The record binds the interpretation to the offered options. -/
def recognizes (options : List String) (body choice : String) (reviewed explained : Bool) : Bool :=
  (!reviewed || explained) &&
  (if options.isEmpty then body == choice else
    (options.filter (· == choice)).length == 1 &&
    (body == choice || (!options.contains body && explained)))

theorem original_text_required (body choice : String) (reviewed explained : Bool)
    (h : recognizes [] body choice reviewed explained = true) : body = choice := by
  simp [recognizes] at h
  exact h.2

theorem interpretation_needs_explanation (options : List String) (body choice : String)
    (reviewed : Bool) (different : body ≠ choice) :
    recognizes options body choice reviewed false = false := by
  simp [recognizes, different]

theorem later_review_needs_explanation (options : List String) (body choice : String) :
    recognizes options body choice true false = false := by simp [recognizes]

theorem cannot_reverse_a_literal_option (options : List String) (body choice : String)
    (reviewed explained : Bool) (literal : body ∈ options) (different : body ≠ choice) :
    recognizes options body choice reviewed explained = false := by
  simp [recognizes, different, literal]

theorem one_offered_choice (options : List String) (body choice : String)
    (reviewed explained : Bool) (offered : options ≠ [])
    (h : recognizes options body choice reviewed explained = true) :
    (options.filter (· == choice)).length = 1 := by
  cases options with
  | nil => contradiction
  | cons x xs =>
    simp only [recognizes, List.isEmpty_cons, Bool.false_eq_true, ↓reduceIte,
      Bool.and_eq_true, beq_iff_eq] at h
    exact h.2.1

/-- The caller parses the exact installation object ID and reads the report. -/
def installationBound (options : List String) (install reported verbatim : Bool) : Bool :=
  options.isEmpty || !install ||
    (reported && (verbatim || (options.length == 2 && options.contains "Hold")))

theorem interpreted_installation_is_bound_to_a_report (options : List String)
    (reported : Bool) (offered : options ≠ [])
    (h : installationBound options true reported false = true) :
    reported ∧ options.length = 2 ∧ "Hold" ∈ options := by
  simpa [installationBound, offered] using h

def compatibleReview (options : List String) (later choice : String) : Bool :=
  !options.contains later || later == choice

theorem later_alternative_blocks (options : List String) (later choice : String)
    (literal : later ∈ options) (different : later ≠ choice) :
    compatibleReview options later choice = false := by
  simp [compatibleReview, literal, different]

end AcWorkspace
