// Generated from issues/spec/Contract.lean and Emit.lean.
use super::Facts;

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
pub const NOTE_TEMPLATE: &str = "---\nprofile: design\n---\n\nDescribe the problem, affected consumer, and constraints that make this decision necessary.\n\n## Existing practice\n\nSay how the legacy runtime or an existing tool already handles this problem and what is taken from it.\nWhen none was found, say so and where you looked.\n\n## Comparison\n\nCompare the proposal with at least 2 other alternatives using relevant evidence and costs; consider reuse or a manual approach where useful.\n\n| Option | Capability and tradeoffs | Evidence |\n|---|---|---|\n| Proposal | | |\n| Alternative 1 | | |\n| Alternative 2 | | |\n\n## Smaller alternative\n\nName the smaller approach that was tried or considered and why it was dropped.\n\n## Rule placement\n\nGive one row per decision, transition or selection this design introduces or changes.\nDecisions live in Lean and concurrency in TLA+; a Handwritten row says why a model cannot hold the rule and which test remains.\nWhen there is none, replace the table with the line `This design introduces or changes no decision, transition or selection.`\n\n| Rule | Lives in | Why a model cannot hold it | Remaining test |\n|---|---|---|---|\n| | Lean, TLA+ or Handwritten | | |\n\n## Recommendation\n\nExplain the choice and the assumption most likely to change it; link the original request and relevant decisions.\n\n## Acceptance\n\nDescribe the smallest observation or experiment that can validate the choice for its consumer.\n";

#[allow(clippy::nonminimal_bool)]
#[rustfmt::skip]
pub fn check(facts: &Facts) -> Vec<&'static str> {
    let mut errors = Vec::new();
    if !(facts.title) { errors.push("title must contain nonblank text. See docs/adr/Issue Admission and Structure.md."); }
    if !(facts.summary) { errors.push("body must start with a paragraph describing the problem and affected consumer. See docs/adr/Issue Admission and Structure.md."); }
    if !(facts.acceptance) { errors.push("Acceptance must describe an observable consumer outcome. See docs/adr/Issue Admission and Structure.md."); }
    if !(!facts.design || facts.existing_practice) { errors.push("Existing practice must say how the legacy runtime or an existing tool already handles this and what is taken from it, or that none was found and where the author looked. See docs/Development.md#writing-work."); }
    if !(!facts.design || facts.proposal) { errors.push("Comparison must contain a complete proposal row. See docs/adr/Issue Admission and Structure.md."); }
    if !(!facts.design || facts.alternatives >= 2) { errors.push("Comparison must include at least 2 distinct alternatives after the proposal. See docs/adr/Issue Admission and Structure.md."); }
    if !(!facts.design || facts.comparison_evidence) { errors.push("Each Comparison row must include its option, capability and tradeoffs, and evidence. See docs/adr/Issue Admission and Structure.md."); }
    if !(!facts.design || facts.smaller_alternative) { errors.push("Smaller alternative must name the smaller approach tried or considered and why it was dropped. See docs/Development.md#writing-work."); }
    if !(!facts.design || facts.no_rules == facts.rule_rows.is_empty()) { errors.push("Rule placement must contain either a table with one row per decision, transition or selection, or only the line: This design introduces or changes no decision, transition or selection. See docs/Development.md#writing-work."); }
    if !(!facts.design || facts.rule_rows.iter().all(|row| row.rule && (["Lean","TLA+"].contains(&row.home.as_str()) || row.home == "Handwritten" && row.reason && row.test))) { errors.push("Each Rule placement row must name its rule and live in Lean, TLA+ or Handwritten; a Handwritten row must say why a model cannot hold it and which test remains. See docs/Development.md#writing-work."); }
    if !(!facts.design || facts.recommendation) { errors.push("Recommendation must explain the choice and what could change it. See docs/adr/Issue Admission and Structure.md."); }
    errors
}

#[allow(clippy::nonminimal_bool)]
#[rustfmt::skip]
pub fn check_note(present: bool, listed: bool, facts: &Facts) -> Vec<&'static str> {
    let mut errors = Vec::new();
    if !(!present || facts.design || listed) { errors.push("A note directly in the design directory must start with profile: design frontmatter; start from ac docs template design, and put a qualification record or other non-design record in a subfolder. See docs/Documentation.md#metadata-and-links."); }
    if !(!listed || present && !facts.design) { errors.push("A design-baseline.txt entry must name an existing note without profile: design; remove this entry. See docs/Documentation.md#metadata-and-links."); }
    if !(!(present && facts.design)) { errors.extend(check(facts)); }
    errors
}
