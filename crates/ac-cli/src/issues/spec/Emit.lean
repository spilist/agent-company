import Contract

namespace AcIssues

open Lean

def comparisonColumns : List String := ["Option", "Capability and tradeoffs", "Evidence"]

def rustSource : String :=
  "use super::Facts;\n\npub const COMPARISON_COLUMNS: &[&str] = &[" ++ String.intercalate ", " (comparisonColumns.map fun s => (toJson s).compress) ++ "];\n\n#[allow(clippy::nonminimal_bool)]\n#[rustfmt::skip]\npub fn check(facts: &Facts) -> Vec<&'static str> {\n    let mut errors = Vec::new();\n" ++
  String.join (rules.map fun rule =>
    s!"    if !({rule.rust}) \{ errors.push({(toJson (rule.remedy ++ " See docs/adr/0004-issue-admission-and-structure.md.")).compress}); }\n") ++
  "    errors\n}\n"

def designTemplate : String :=
  "---\nname: Design\nabout: Compare a proposal with alternatives against a concrete outcome.\nlabels: design\n---\n\n" ++
  "Describe the problem, affected consumer, and constraints that make this decision necessary.\n\n" ++
  "## Comparison\n\nCompare the proposal with at least " ++ toString minimumAlternatives ++
  " other alternatives using relevant evidence and costs; consider reuse or a manual approach where useful.\n\n" ++
  "| " ++ String.intercalate " | " comparisonColumns ++ " |\n|---|---|---|\n| Proposal | | |\n" ++
  String.join ((List.range minimumAlternatives).map fun i => s!"| Alternative {i + 1} | | |\n") ++
  "\n## Recommendation\n\nExplain the choice and the assumption most likely to change it; link the original request and relevant decisions.\n\n" ++
  "## Acceptance\n\nDescribe the smallest observation or experiment that can validate the choice for its consumer.\n"

end AcIssues
