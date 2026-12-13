import Lean

namespace AcWorkspace

/-- Main supplies the interpretation. The journal checks the offered choice
and the explanation without classifying the language of the conversation. -/
def recognizes (verbatim noOptions unique literal reviewed explained : Bool) : Bool :=
  (!reviewed || explained) &&
  ((noOptions && verbatim) || (unique && (verbatim || (!literal && explained))))

theorem interpretation_needs_explanation (noOptions unique literal reviewed : Bool)
    : recognizes false noOptions unique literal reviewed false = false := by
  simp [recognizes]

theorem cannot_reverse_a_literal_option (noOptions unique reviewed explained : Bool)
    : recognizes false noOptions unique true reviewed explained = false := by
  simp [recognizes]

/-- A release interpretation must name the only installation on a current report. -/
def installationBound (install reported verbatim binary : Bool) : Bool :=
  !install || (reported && (verbatim || binary))

theorem interpreted_installation_is_bound_to_a_report (reported binary : Bool)
    (h : installationBound true reported false binary = true) :
    reported ∧ binary := by
  simpa [installationBound] using h

/-- A later explicit alternative takes precedence over an earlier interpretation. -/
def compatibleReview (literal same : Bool) : Bool := !literal || same

theorem later_alternative_blocks : compatibleReview true false = false := by decide

end AcWorkspace
