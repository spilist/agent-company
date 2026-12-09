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

def RuleRow.placed (row : RuleRow) : Bool :=
  row.rule && (modelHomes.contains row.home || (row.home == handwrittenHome && row.reason && row.test))

/-- Whether a comparison names enough alternatives after its proposal. -/
def enough (alternatives : Nat) : Bool := minimumAlternatives ≤ alternatives

structure Facts where
  title : Bool
  summary : Bool
  design : Bool
  existingPractice : Bool
  proposal : Bool
  /-- Whether the comparison names enough alternatives. -/
  alternatives : Bool
  comparisonEvidence : Bool
  smallerAlternative : Bool
  noRules : Bool
  /-- Whether the rule placement table has a row. -/
  rows : Bool
  /-- Whether every rule placement row is placed. -/
  placed : Bool
  recommendation : Bool
  acceptance : Bool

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
  | .alternatives => !facts.design || facts.alternatives
  | .comparisonEvidence => !facts.design || facts.comparisonEvidence
  | .smallerAlternative => !facts.design || facts.smallerAlternative
  | .rulesStated => !facts.design || (facts.noRules == !facts.rows)
  | .rulesPlaced => !facts.design || facts.placed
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

theorem design_requires_alternatives (facts : Facts) (count : Nat)
    (read : facts.alternatives = enough count)
    (accepted : admits facts = true) (design : facts.design = true) :
    minimumAlternatives ≤ count := by
  have checked := List.all_eq_true.mp accepted .alternatives (by simp [rules])
  simpa [Rule.holds, design, read, enough] using checked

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
    facts.noRules = true ∧ facts.rows = false ∨ facts.noRules = false ∧ facts.rows = true := by
  have checked := List.all_eq_true.mp accepted .rulesStated (by simp [rules])
  simp only [Rule.holds, design, Bool.not_true, Bool.false_or] at checked
  cases stated : facts.noRules <;> cases rows : facts.rows <;> simp_all

theorem handwritten_rule_requires_reason_and_test (facts : Facts) (rows : List RuleRow)
    (read : facts.placed = rows.all RuleRow.placed)
    (accepted : admits facts = true) (design : facts.design = true)
    (row : RuleRow) (member : row ∈ rows) (handwritten : row.home = handwrittenHome) :
    row.reason = true ∧ row.test = true := by
  have checked := List.all_eq_true.mp accepted .rulesPlaced (by simp [rules])
  simp only [Rule.holds, design, Bool.not_true, Bool.false_or, read] at checked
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
    admits ⟨true, true, false, false, false, false, false, false, false, false, true, false, true⟩ = true := by decide

theorem complete_design_is_admitted :
    admits ⟨true, true, true, true, true, enough 2, true, true, false, true,
      [⟨true, "Lean", false, false⟩, ⟨true, "Handwritten", true, true⟩].all RuleRow.placed, true, true⟩ = true := by decide

theorem design_without_rules_is_admitted :
    admits ⟨true, true, true, true, true, enough 2, true, true, true, false, true, true, true⟩ = true := by decide

def noRulesStatement : String := "This design introduces or changes no decision, transition or selection."

def homeNames : String := String.intercalate ", " modelHomes ++ " or " ++ handwrittenHome

def Rule.remedy : Rule → String
  | .title => "title must contain nonblank text."
  | .summary => "body must start with a paragraph describing the problem and affected consumer."
  | .acceptance => "Acceptance must describe an observable consumer outcome."
  | .existingPractice => "Existing practice must say how the legacy runtime or an existing tool already handles this and what is taken from it, or that none was found and where the author looked."
  | .proposal => "Comparison must contain a complete proposal row."
  | .alternatives => "Comparison must include at least " ++ toString minimumAlternatives ++ " distinct alternatives after the proposal."
  | .comparisonEvidence => "Each Comparison row must include its option, capability and tradeoffs, and evidence."
  | .smallerAlternative => "Smaller alternative must name the smaller approach tried or considered and why it was dropped."
  | .rulesStated => "Rule placement must contain either a table with one row per decision, transition or selection, or only the line: " ++ noRulesStatement
  | .rulesPlaced => "Each Rule placement row must name its rule and live in " ++ homeNames ++ "; a " ++ handwrittenHome ++ " row must say why a model cannot hold it and which test remains."
  | .recommendation => "Recommendation must explain the choice and what could change it."

def Rule.reference : Rule → String
  | .existingPractice | .smallerAlternative | .rulesStated | .rulesPlaced => "docs/Development.md#writing-work"
  | _ => "docs/adr/Issue Admission and Structure.md"

/-- What the author is told for each rule a draft fails, in the order of the rules. -/
def check (facts : Facts) : List String :=
  (rules.filter fun rule => !rule.holds facts).map fun rule => rule.remedy ++ " See " ++ rule.reference ++ "."

theorem a_draft_is_admitted_exactly_when_nothing_is_told (facts : Facts) :
    check facts = [] ↔ admits facts = true := by
  simp [check, admits, List.filter_eq_nil_iff]

def noteKey : String := "profile"

def noteValue : String := "design"

def baselineName : String := "design-baseline.txt"

def NoteRule.errors (rule : NoteRule) (facts : Facts) : List String :=
  match rule with
  | .designOrListed => ["A note directly in the design directory must start with " ++ noteKey ++ ": " ++ noteValue ++ " frontmatter; start from ac docs template design, and put a qualification record or other non-design record in a subfolder. See docs/Documentation.md#metadata-and-links."]
  | .liveEntry => ["A " ++ baselineName ++ " entry must name an existing note without " ++ noteKey ++ ": " ++ noteValue ++ "; remove this entry. See docs/Documentation.md#metadata-and-links."]
  | .admission => check facts

/-- What the author of a design note is told, in the order of the note rules. -/
def checkNote (present listed : Bool) (facts : Facts) : List String :=
  (noteRules.filter fun rule => !rule.holds present listed facts).flatMap fun rule => rule.errors facts

theorem a_note_is_admitted_exactly_when_nothing_is_told (present listed : Bool) (facts : Facts) :
    checkNote present listed facts = [] ↔ admitsNote present listed facts = true := by
  have told := a_draft_is_admitted_exactly_when_nothing_is_told facts
  cases present <;> cases listed <;> cases design : facts.design <;>
    simp [checkNote, admitsNote, noteRules, NoteRule.holds, NoteRule.errors, design, told]

end AcIssues
