import Lean

namespace AcIssues

def minimumAlternatives : Nat := 2

structure Facts where
  title : Bool
  summary : Bool
  design : Bool
  proposal : Bool
  alternatives : Nat
  comparisonEvidence : Bool
  recommendation : Bool
  acceptance : Bool
  deriving Repr, Lean.FromJson

inductive Rule where
  | title | summary | acceptance | proposal | alternatives | comparisonEvidence | recommendation
  deriving Repr, DecidableEq

def rules : List Rule := [.title, .summary, .acceptance, .proposal, .alternatives, .comparisonEvidence, .recommendation]

def Rule.holds (rule : Rule) (facts : Facts) : Bool :=
  match rule with
  | .title => facts.title
  | .summary => facts.summary
  | .acceptance => facts.acceptance
  | .proposal => !facts.design || facts.proposal
  | .alternatives => !facts.design || minimumAlternatives ≤ facts.alternatives
  | .comparisonEvidence => !facts.design || facts.comparisonEvidence
  | .recommendation => !facts.design || facts.recommendation

def admits (facts : Facts) : Bool := rules.all fun rule => rule.holds facts

theorem design_requires_alternatives (facts : Facts)
    (accepted : admits facts = true) (design : facts.design = true) :
    minimumAlternatives ≤ facts.alternatives := by
  have checked := List.all_eq_true.mp accepted .alternatives (by simp [rules])
  simpa [Rule.holds, design] using checked

theorem design_requires_evidence (facts : Facts)
    (accepted : admits facts = true) (design : facts.design = true) :
    facts.comparisonEvidence = true := by
  have checked := List.all_eq_true.mp accepted .comparisonEvidence (by simp [rules])
  simpa [Rule.holds, design] using checked

theorem design_requires_proposal (facts : Facts)
    (accepted : admits facts = true) (design : facts.design = true) :
    facts.proposal = true := by
  have checked := List.all_eq_true.mp accepted .proposal (by simp [rules])
  simpa [Rule.holds, design] using checked

theorem complete_work_is_admitted :
    admits ⟨true, true, false, false, 0, false, false, true⟩ = true := by decide

theorem complete_design_is_admitted :
    admits ⟨true, true, true, true, 2, true, true, true⟩ = true := by decide

def Rule.rust : Rule → String
  | .title => "facts.title"
  | .summary => "facts.summary"
  | .acceptance => "facts.acceptance"
  | .proposal => "!facts.design || facts.proposal"
  | .alternatives => s!"!facts.design || facts.alternatives >= {minimumAlternatives}"
  | .comparisonEvidence => "!facts.design || facts.comparison_evidence"
  | .recommendation => "!facts.design || facts.recommendation"

def Rule.remedy : Rule → String
  | .title => "title must contain nonblank text."
  | .summary => "body must start with a paragraph describing the problem and affected consumer."
  | .acceptance => "Acceptance must describe an observable consumer outcome."
  | .proposal => "Comparison must contain a complete proposal row."
  | .alternatives => s!"Comparison must include at least {minimumAlternatives} distinct alternatives after the proposal."
  | .comparisonEvidence => "Each Comparison row must include its option, capability and tradeoffs, and evidence."
  | .recommendation => "Recommendation must explain the choice and what could change it."

end AcIssues
