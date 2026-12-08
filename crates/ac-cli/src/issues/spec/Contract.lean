import Lean

namespace AcIssues

def minimumAlternatives : Nat := 2

def modelHomes : List String := ["Lean", "TLA+"]

def handwrittenHome : String := "Handwritten"

structure RuleRow where
  rule : Bool
  home : String
  reason : Bool
  test : Bool
  deriving Repr, Lean.FromJson

def RuleRow.placed (row : RuleRow) : Bool :=
  row.rule && (modelHomes.contains row.home || (row.home == handwrittenHome && row.reason && row.test))

structure Facts where
  title : Bool
  summary : Bool
  design : Bool
  existingPractice : Bool
  proposal : Bool
  alternatives : Nat
  comparisonEvidence : Bool
  smallerAlternative : Bool
  noRules : Bool
  ruleRows : List RuleRow
  recommendation : Bool
  acceptance : Bool
  deriving Repr, Lean.FromJson

inductive Rule where
  | title | summary | acceptance | existingPractice | proposal | alternatives | comparisonEvidence | smallerAlternative
  | rulesStated | rulesPlaced | recommendation
  deriving Repr, DecidableEq

def rules : List Rule := [.title, .summary, .acceptance, .existingPractice, .proposal, .alternatives, .comparisonEvidence,
  .smallerAlternative, .rulesStated, .rulesPlaced, .recommendation]

def Rule.holds (rule : Rule) (facts : Facts) : Bool :=
  match rule with
  | .title => facts.title
  | .summary => facts.summary
  | .acceptance => facts.acceptance
  | .existingPractice => !facts.design || facts.existingPractice
  | .proposal => !facts.design || facts.proposal
  | .alternatives => !facts.design || minimumAlternatives ≤ facts.alternatives
  | .comparisonEvidence => !facts.design || facts.comparisonEvidence
  | .smallerAlternative => !facts.design || facts.smallerAlternative
  | .rulesStated => !facts.design || (facts.noRules == facts.ruleRows.isEmpty)
  | .rulesPlaced => !facts.design || facts.ruleRows.all RuleRow.placed
  | .recommendation => !facts.design || facts.recommendation

def admits (facts : Facts) : Bool := rules.all fun rule => rule.holds facts

inductive NoteRule where
  | designOrListed | liveEntry | admission
  deriving Repr, DecidableEq

def noteRules : List NoteRule := [.designOrListed, .liveEntry, .admission]

def NoteRule.holds (rule : NoteRule) (present listed : Bool) (facts : Facts) : Bool :=
  match rule with
  | .designOrListed => !present || facts.design || listed
  | .liveEntry => !listed || (present && !facts.design)
  | .admission => !(present && facts.design) || admits facts

def admitsNote (present listed : Bool) (facts : Facts) : Bool :=
  noteRules.all fun rule => rule.holds present listed facts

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

theorem design_requires_existing_practice (facts : Facts)
    (accepted : admits facts = true) (design : facts.design = true) :
    facts.existingPractice = true := by
  have checked := List.all_eq_true.mp accepted .existingPractice (by simp [rules])
  simpa [Rule.holds, design] using checked

theorem design_requires_smaller_alternative (facts : Facts)
    (accepted : admits facts = true) (design : facts.design = true) :
    facts.smallerAlternative = true := by
  have checked := List.all_eq_true.mp accepted .smallerAlternative (by simp [rules])
  simpa [Rule.holds, design] using checked

theorem design_states_rule_placement (facts : Facts)
    (accepted : admits facts = true) (design : facts.design = true) :
    facts.noRules = true ∧ facts.ruleRows = [] ∨ facts.noRules = false ∧ facts.ruleRows ≠ [] := by
  have checked := List.all_eq_true.mp accepted .rulesStated (by simp [rules])
  simp only [Rule.holds, design, Bool.not_true, Bool.false_or] at checked
  cases stated : facts.noRules <;> cases rows : facts.ruleRows <;> simp_all

theorem handwritten_rule_requires_reason_and_test (facts : Facts)
    (accepted : admits facts = true) (design : facts.design = true)
    (row : RuleRow) (member : row ∈ facts.ruleRows) (handwritten : row.home = handwrittenHome) :
    row.reason = true ∧ row.test = true := by
  have checked := List.all_eq_true.mp accepted .rulesPlaced (by simp [rules])
  simp only [Rule.holds, design, Bool.not_true, Bool.false_or] at checked
  have placed := List.all_eq_true.mp checked row member
  simp [RuleRow.placed, handwritten, modelHomes, handwrittenHome] at placed
  exact ⟨placed.2.1, placed.2.2⟩

theorem placed_rule_has_a_declared_home (row : RuleRow) (placed : row.placed = true) :
    row.home ∈ modelHomes ∨ row.home = handwrittenHome := by
  simp only [RuleRow.placed, Bool.and_eq_true, Bool.or_eq_true, List.contains_iff_mem,
    beq_iff_eq] at placed
  rcases placed.2 with model | handwritten
  · exact Or.inl model
  · exact Or.inr handwritten.1.1

theorem unlisted_note_is_an_admitted_design (listed : Bool) (facts : Facts)
    (accepted : admitsNote true listed facts = true) (unlisted : listed = false) :
    facts.design = true ∧ admits facts = true := by
  simp [admitsNote, noteRules, NoteRule.holds, unlisted] at accepted
  exact ⟨accepted.1, by simpa [accepted.1] using accepted.2⟩

theorem listed_entry_is_a_present_unmarked_note (present : Bool) (facts : Facts)
    (accepted : admitsNote present true facts = true) :
    present = true ∧ facts.design = false := by
  simp [admitsNote, noteRules, NoteRule.holds] at accepted
  exact accepted.1

theorem listed_unmarked_note_is_admitted (facts : Facts) (unmarked : facts.design = false) :
    admitsNote true true facts = true := by
  simp [admitsNote, noteRules, NoteRule.holds, unmarked]

theorem absent_unlisted_path_is_admitted (facts : Facts) :
    admitsNote false false facts = true := by
  simp [admitsNote, noteRules, NoteRule.holds]

theorem complete_work_is_admitted :
    admits ⟨true, true, false, false, false, 0, false, false, false, [], false, true⟩ = true := by decide

theorem complete_design_is_admitted :
    admits ⟨true, true, true, true, true, 2, true, true, false,
      [⟨true, "Lean", false, false⟩, ⟨true, "Handwritten", true, true⟩], true, true⟩ = true := by decide

theorem design_without_rules_is_admitted :
    admits ⟨true, true, true, true, true, 2, true, true, true, [], true, true⟩ = true := by decide

def RuleRow.rust : String :=
  s!"row.rule && ({(Lean.toJson modelHomes).compress}.contains(&row.home.as_str()) || row.home == {(Lean.toJson handwrittenHome).compress} && row.reason && row.test)"

def Rule.rust : Rule → String
  | .title => "facts.title"
  | .summary => "facts.summary"
  | .acceptance => "facts.acceptance"
  | .existingPractice => "!facts.design || facts.existing_practice"
  | .proposal => "!facts.design || facts.proposal"
  | .alternatives => s!"!facts.design || facts.alternatives >= {minimumAlternatives}"
  | .comparisonEvidence => "!facts.design || facts.comparison_evidence"
  | .smallerAlternative => "!facts.design || facts.smaller_alternative"
  | .rulesStated => "!facts.design || facts.no_rules == facts.rule_rows.is_empty()"
  | .rulesPlaced => s!"!facts.design || facts.rule_rows.iter().all(|row| {RuleRow.rust})"
  | .recommendation => "!facts.design || facts.recommendation"

def noRulesStatement : String := "This design introduces or changes no decision, transition or selection."

def homeNames : String := String.intercalate ", " modelHomes ++ " or " ++ handwrittenHome

def Rule.remedy : Rule → String
  | .title => "title must contain nonblank text."
  | .summary => "body must start with a paragraph describing the problem and affected consumer."
  | .acceptance => "Acceptance must describe an observable consumer outcome."
  | .existingPractice => "Existing practice must say how the legacy runtime or an existing tool already handles this and what is taken from it, or that none was found and where the author looked."
  | .proposal => "Comparison must contain a complete proposal row."
  | .alternatives => s!"Comparison must include at least {minimumAlternatives} distinct alternatives after the proposal."
  | .comparisonEvidence => "Each Comparison row must include its option, capability and tradeoffs, and evidence."
  | .smallerAlternative => "Smaller alternative must name the smaller approach tried or considered and why it was dropped."
  | .rulesStated => s!"Rule placement must contain either a table with one row per decision, transition or selection, or only the line: {noRulesStatement}"
  | .rulesPlaced => s!"Each Rule placement row must name its rule and live in {homeNames}; a {handwrittenHome} row must say why a model cannot hold it and which test remains."
  | .recommendation => "Recommendation must explain the choice and what could change it."

def Rule.reference : Rule → String
  | .existingPractice | .smallerAlternative | .rulesStated | .rulesPlaced => "docs/Development.md#writing-work"
  | _ => "docs/adr/Issue Admission and Structure.md"

def noteKey : String := "profile"

def noteValue : String := "design"

def baselineName : String := "design-baseline.txt"

def NoteRule.rust : NoteRule → String
  | .designOrListed => "!present || facts.design || listed"
  | .liveEntry => "!listed || present && !facts.design"
  | .admission => "!(present && facts.design)"

def NoteRule.remedy : NoteRule → Option String
  | .designOrListed => some s!"A note directly in the design directory must start with {noteKey}: {noteValue} frontmatter; start from ac docs template design, and put a qualification record or other non-design record in a subfolder. See docs/Documentation.md#metadata-and-links."
  | .liveEntry => some s!"A {baselineName} entry must name an existing note without {noteKey}: {noteValue}; remove this entry. See docs/Documentation.md#metadata-and-links."
  | .admission => none

end AcIssues
