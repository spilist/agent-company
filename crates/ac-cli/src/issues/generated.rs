use super::Facts;

pub const COMPARISON_COLUMNS: &[&str] = &["Option", "Capability and tradeoffs", "Evidence"];

#[allow(clippy::nonminimal_bool)]
#[rustfmt::skip]
pub fn check(facts: &Facts) -> Vec<&'static str> {
    let mut errors = Vec::new();
    if !(facts.title) { errors.push("title must contain nonblank text. See docs/adr/0004-issue-admission-and-structure.md."); }
    if !(facts.summary) { errors.push("body must start with a paragraph describing the problem and affected consumer. See docs/adr/0004-issue-admission-and-structure.md."); }
    if !(facts.acceptance) { errors.push("Acceptance must describe an observable consumer outcome. See docs/adr/0004-issue-admission-and-structure.md."); }
    if !(!facts.design || facts.proposal) { errors.push("Comparison must contain a complete proposal row. See docs/adr/0004-issue-admission-and-structure.md."); }
    if !(!facts.design || facts.alternatives >= 2) { errors.push("Comparison must include at least 2 distinct alternatives after the proposal. See docs/adr/0004-issue-admission-and-structure.md."); }
    if !(!facts.design || facts.comparison_evidence) { errors.push("Each Comparison row must include its option, capability and tradeoffs, and evidence. See docs/adr/0004-issue-admission-and-structure.md."); }
    if !(!facts.design || facts.recommendation) { errors.push("Recommendation must explain the choice and what could change it. See docs/adr/0004-issue-admission-and-structure.md."); }
    errors
}
