// Generated from issues/spec/Contract.lean and Emit.lean.
pub const COMPARISON_COLUMNS: &[&str] = &["Option", "Capability and tradeoffs", "Evidence"];
pub const PRACTICE_SECTION: &str = "Existing practice";
pub const SMALLER_SECTION: &str = "Smaller alternative";
pub const RULES_SECTION: &str = "Rule placement";
#[rustfmt::skip]
pub const RULE_COLUMNS: &[&str] = &["Rule", "Lives in", "Why a model cannot hold it", "Remaining test"];
#[rustfmt::skip]
pub const NO_RULES: &str = "This design introduces or changes no decision, transition or selection.";
pub const NOTE_MARKER: (&str, &str) = ("profile", "design");
pub const NOTE_BASELINE: &str = "design-baseline.txt";
pub const NOTE_TEMPLATE: &str = "---\nprofile: design\n---\n\nState the required consumer outcome, constraints and proof obligation. Even for test-only changes, trace the rule to execution through generation or checked correspondence.\n\n## Existing practice\n\nStart with the existing implementation, what you can reuse and what that lets you delete.\nIf reuse fails, show the gap or where you looked and found nothing.\n\n## Comparison\n\nCompare the proposal with at least 2 other alternatives on evidence and cost, evaluating reuse first.\n\n| Option | Capability and tradeoffs | Evidence |\n|---|---|---|\n| Proposal | | |\n| Alternative 1 | | |\n| Alternative 2 | | |\n\n## Smaller alternative\n\nName the smaller approach that was tried or considered and why it was dropped.\n\n## Rule placement\n\nGive one row per new or changed decision, transition or selection.\nName the Lean theorem for a decision or the TLA+ property and bounds for concurrency. For Handwritten, explain the model gap and name the test.\nWhen there is none, replace the table with the line `This design introduces or changes no decision, transition or selection.`\n\n| Rule | Lives in | Why a model cannot hold it | Remaining test |\n|---|---|---|---|\n| | Lean, TLA+ or Handwritten | | |\n\n## Recommendation\n\nExplain the choice and the assumption most likely to change it. Link the original request and relevant decisions.\n\n## Acceptance\n\nWhich violation of the original request could still pass? Remove covered checks and show what catches the same fault before and after.\nFor each retained or new handwritten test, show the smallest real execution that exposes a fault the others miss.\n";

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn minimum_alternatives() -> u64 {
    2
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn model_homes() -> Vec<String> {
    vec!["Lean".to_owned(), "TLA+".to_owned()]
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn handwritten_home() -> String {
    "Handwritten".to_owned()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleRow {
    pub rule: bool,
    pub home: String,
    pub reason: bool,
    pub test: bool,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn rule_row_placed(row: &RuleRow) -> bool {
    row.rule && ((&model_homes()).iter().any(|candidate| *candidate == *(&row.home)) || (((*(&row.home) == *(&handwritten_home())) && row.reason) && row.test))
}

/// Whether a comparison names enough alternatives after its proposal.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn enough(alternatives: u64) -> bool {
    minimum_alternatives() <= alternatives
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    pub title: bool,
    pub summary: bool,
    pub design: bool,
    pub existing_practice: bool,
    pub proposal: bool,
    /// Whether the comparison names enough alternatives.
    pub alternatives: bool,
    pub comparison_evidence: bool,
    pub smaller_alternative: bool,
    pub no_rules: bool,
    /// Whether the rule placement table has a row.
    pub rows: bool,
    /// Whether every rule placement row is placed.
    pub placed: bool,
    pub recommendation: bool,
    pub acceptance: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    Title,
    Summary,
    Acceptance,
    ExistingPractice,
    Proposal,
    Alternatives,
    ComparisonEvidence,
    SmallerAlternative,
    RulesStated,
    RulesPlaced,
    Recommendation,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn rules() -> Vec<Rule> {
    vec![Rule::Title, Rule::Summary, Rule::Acceptance, Rule::ExistingPractice, Rule::Proposal, Rule::Alternatives, Rule::ComparisonEvidence, Rule::SmallerAlternative, Rule::RulesStated, Rule::RulesPlaced, Rule::Recommendation]
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn rule_holds(rule: Rule, facts: &Facts) -> bool {
    match rule {
        Rule::Title => facts.title,
        Rule::Summary => facts.summary,
        Rule::Acceptance => facts.acceptance,
        Rule::ExistingPractice => !facts.design || facts.existing_practice,
        Rule::Proposal => !facts.design || facts.proposal,
        Rule::Alternatives => !facts.design || facts.alternatives,
        Rule::ComparisonEvidence => !facts.design || facts.comparison_evidence,
        Rule::SmallerAlternative => !facts.design || facts.smaller_alternative,
        Rule::RulesStated => !facts.design || (facts.no_rules == !facts.rows),
        Rule::RulesPlaced => !facts.design || facts.placed,
        Rule::Recommendation => !facts.design || facts.recommendation,
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn admits(facts: &Facts) -> bool {
    (&rules()).iter().all(|&rule| rule_holds(rule, facts))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteRule {
    DesignOrListed,
    LiveEntry,
    Admission,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn note_rules() -> Vec<NoteRule> {
    vec![NoteRule::DesignOrListed, NoteRule::LiveEntry, NoteRule::Admission]
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn note_rule_holds(rule: NoteRule, present: bool, listed: bool, facts: &Facts) -> bool {
    match rule {
        NoteRule::DesignOrListed => (!present || facts.design) || listed,
        NoteRule::LiveEntry => !listed || (present && !facts.design),
        NoteRule::Admission => !(present && facts.design) || admits(facts),
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn no_rules_statement() -> String {
    "This design introduces or changes no decision, transition or selection.".to_owned()
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn home_names() -> String {
    [[(&model_homes()).join(&", ".to_owned()), " or ".to_owned()].concat(), handwritten_home()].concat()
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn rule_remedy(x: Rule) -> String {
    match x {
        Rule::Title => "title must contain nonblank text.".to_owned(),
        Rule::Summary => "body must start with a paragraph describing the problem and affected consumer.".to_owned(),
        Rule::Acceptance => "Acceptance must describe an observable consumer outcome.".to_owned(),
        Rule::ExistingPractice => "Existing practice must say how the legacy runtime or an existing tool already handles this and what is taken from it, or that none was found and where the author looked.".to_owned(),
        Rule::Proposal => "Comparison must contain a complete proposal row.".to_owned(),
        Rule::Alternatives => [["Comparison must include at least ".to_owned(), minimum_alternatives().to_string()].concat(), " distinct alternatives after the proposal.".to_owned()].concat(),
        Rule::ComparisonEvidence => "Each Comparison row must include its option, capability and tradeoffs, and evidence.".to_owned(),
        Rule::SmallerAlternative => "Smaller alternative must name the smaller approach tried or considered and why it was dropped.".to_owned(),
        Rule::RulesStated => ["Rule placement must contain either a table with one row per decision, transition or selection, or only the line: ".to_owned(), no_rules_statement()].concat(),
        Rule::RulesPlaced => [[[["Each Rule placement row must name its rule and live in ".to_owned(), home_names()].concat(), "; a ".to_owned()].concat(), handwritten_home()].concat(), " row must say why a model cannot hold it and which test remains.".to_owned()].concat(),
        Rule::Recommendation => "Recommendation must explain the choice and what could change it.".to_owned(),
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn rule_reference(x: Rule) -> String {
    match x {
        Rule::ExistingPractice => "docs/Development.md#writing-work".to_owned(),
        Rule::SmallerAlternative => "docs/Development.md#writing-work".to_owned(),
        Rule::RulesStated => "docs/Development.md#writing-work".to_owned(),
        Rule::RulesPlaced => "docs/Development.md#writing-work".to_owned(),
        _ => "docs/adr/Issue Admission and Structure.md".to_owned(),
    }
}

/// What the author is told for each rule a draft fails, in the order of the rules.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn check(facts: &Facts) -> Vec<String> {
    (&(&rules()).iter().filter(|&&rule_1| !rule_holds(rule_1, facts)).cloned().collect::<Vec<_>>()).iter().map(|&rule| [[[rule_remedy(rule), " See ".to_owned()].concat(), rule_reference(rule)].concat(), ".".to_owned()].concat()).collect::<Vec<_>>()
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn note_key() -> String {
    "profile".to_owned()
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn note_value() -> String {
    "design".to_owned()
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn baseline_name() -> String {
    "design-baseline.txt".to_owned()
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn note_rule_errors(rule: NoteRule, facts: &Facts) -> Vec<String> {
    match rule {
        NoteRule::DesignOrListed => vec![[[[["A note directly in the design directory must start with ".to_owned(), note_key()].concat(), ": ".to_owned()].concat(), note_value()].concat(), " frontmatter; start from ac docs template design, and put a qualification record or other non-design record in a subfolder. See docs/Documentation.md#metadata-and-links.".to_owned()].concat()],
        NoteRule::LiveEntry => vec![[[[[[["A ".to_owned(), baseline_name()].concat(), " entry must name an existing note without ".to_owned()].concat(), note_key()].concat(), ": ".to_owned()].concat(), note_value()].concat(), "; remove this entry. See docs/Documentation.md#metadata-and-links.".to_owned()].concat()],
        NoteRule::Admission => check(facts),
    }
}

/// What the author of a design note is told, in the order of the note rules.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn check_note(present: bool, listed: bool, facts: &Facts) -> Vec<String> {
    (&(&note_rules()).iter().filter(|&&rule_1| !note_rule_holds(rule_1, present, listed, facts)).cloned().collect::<Vec<_>>()).iter().flat_map(|&rule| note_rule_errors(rule, facts)).collect::<Vec<_>>()
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for RuleRow {
    fn read(value: &serde_json::Value) -> Self {
        Self { rule: crate::test_lean::Case::read(&value[0]), home: crate::test_lean::Case::read(&value[1]), reason: crate::test_lean::Case::read(&value[2]), test: crate::test_lean::Case::read(&value[3]) }
    }
    fn show(&self) -> serde_json::Value {
        serde_json::json!([crate::test_lean::Case::show(&self.rule), crate::test_lean::Case::show(&self.home), crate::test_lean::Case::show(&self.reason), crate::test_lean::Case::show(&self.test)])
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Facts {
    fn read(value: &serde_json::Value) -> Self {
        Self { title: crate::test_lean::Case::read(&value[0]), summary: crate::test_lean::Case::read(&value[1]), design: crate::test_lean::Case::read(&value[2]), existing_practice: crate::test_lean::Case::read(&value[3]), proposal: crate::test_lean::Case::read(&value[4]), alternatives: crate::test_lean::Case::read(&value[5]), comparison_evidence: crate::test_lean::Case::read(&value[6]), smaller_alternative: crate::test_lean::Case::read(&value[7]), no_rules: crate::test_lean::Case::read(&value[8]), rows: crate::test_lean::Case::read(&value[9]), placed: crate::test_lean::Case::read(&value[10]), recommendation: crate::test_lean::Case::read(&value[11]), acceptance: crate::test_lean::Case::read(&value[12]) }
    }
    fn show(&self) -> serde_json::Value {
        serde_json::json!([crate::test_lean::Case::show(&self.title), crate::test_lean::Case::show(&self.summary), crate::test_lean::Case::show(&self.design), crate::test_lean::Case::show(&self.existing_practice), crate::test_lean::Case::show(&self.proposal), crate::test_lean::Case::show(&self.alternatives), crate::test_lean::Case::show(&self.comparison_evidence), crate::test_lean::Case::show(&self.smaller_alternative), crate::test_lean::Case::show(&self.no_rules), crate::test_lean::Case::show(&self.rows), crate::test_lean::Case::show(&self.placed), crate::test_lean::Case::show(&self.recommendation), crate::test_lean::Case::show(&self.acceptance)])
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Rule {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Title" => Self::Title,
            "Summary" => Self::Summary,
            "Acceptance" => Self::Acceptance,
            "ExistingPractice" => Self::ExistingPractice,
            "Proposal" => Self::Proposal,
            "Alternatives" => Self::Alternatives,
            "ComparisonEvidence" => Self::ComparisonEvidence,
            "SmallerAlternative" => Self::SmallerAlternative,
            "RulesStated" => Self::RulesStated,
            "RulesPlaced" => Self::RulesPlaced,
            "Recommendation" => Self::Recommendation,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Title => serde_json::json!(["Title"]),
            Self::Summary => serde_json::json!(["Summary"]),
            Self::Acceptance => serde_json::json!(["Acceptance"]),
            Self::ExistingPractice => serde_json::json!(["ExistingPractice"]),
            Self::Proposal => serde_json::json!(["Proposal"]),
            Self::Alternatives => serde_json::json!(["Alternatives"]),
            Self::ComparisonEvidence => serde_json::json!(["ComparisonEvidence"]),
            Self::SmallerAlternative => serde_json::json!(["SmallerAlternative"]),
            Self::RulesStated => serde_json::json!(["RulesStated"]),
            Self::RulesPlaced => serde_json::json!(["RulesPlaced"]),
            Self::Recommendation => serde_json::json!(["Recommendation"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for NoteRule {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "DesignOrListed" => Self::DesignOrListed,
            "LiveEntry" => Self::LiveEntry,
            "Admission" => Self::Admission,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::DesignOrListed => serde_json::json!(["DesignOrListed"]),
            Self::LiveEntry => serde_json::json!(["LiveEntry"]),
            Self::Admission => serde_json::json!(["Admission"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
pub fn rule(name: &str, args: &[serde_json::Value]) -> Option<serde_json::Value> {
    use crate::test_lean::Case;
    Some(match name {
        "minimum_alternatives" => minimum_alternatives().show(),
        "model_homes" => model_homes().show(),
        "handwritten_home" => handwritten_home().show(),
        "rule_row_placed" => rule_row_placed(&<RuleRow>::read(&args[0])).show(),
        "enough" => enough(Case::read(&args[0])).show(),
        "rules" => rules().show(),
        "rule_holds" => rule_holds(Case::read(&args[0]), &<Facts>::read(&args[1])).show(),
        "admits" => admits(&<Facts>::read(&args[0])).show(),
        "note_rules" => note_rules().show(),
        "note_rule_holds" => note_rule_holds(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), &<Facts>::read(&args[3])).show(),
        "no_rules_statement" => no_rules_statement().show(),
        "home_names" => home_names().show(),
        "rule_remedy" => rule_remedy(Case::read(&args[0])).show(),
        "rule_reference" => rule_reference(Case::read(&args[0])).show(),
        "check" => check(&<Facts>::read(&args[0])).show(),
        "note_key" => note_key().show(),
        "note_value" => note_value().show(),
        "baseline_name" => baseline_name().show(),
        "note_rule_errors" => note_rule_errors(Case::read(&args[0]), &<Facts>::read(&args[1])).show(),
        "check_note" => check_note(Case::read(&args[0]), Case::read(&args[1]), &<Facts>::read(&args[2])).show(),
        _ => return None,
    })
}
