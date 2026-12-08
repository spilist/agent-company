import Contract

namespace AcIssues

open Lean

def comparisonColumns : List String := ["Option", "Capability and tradeoffs", "Evidence"]

def practiceSection : String := "Existing practice"

def smallerSection : String := "Smaller alternative"

def rulesSection : String := "Rule placement"

def ruleColumns : List String := ["Rule", "Lives in", "Why a model cannot hold it", "Remaining test"]

def quoted (text : String) : String := (toJson text).compress

def strings (values : List String) : String := "&[" ++ String.intercalate ", " (values.map quoted) ++ "]"

def tableHead (columns : List String) : String :=
  "| " ++ String.intercalate " | " columns ++ " |\n|" ++ String.join (columns.map fun _ => "---|") ++ "\n"

def designBody : String :=
  "Describe the problem, affected consumer, and constraints that make this decision necessary.\n\n" ++
  s!"## {practiceSection}\n\nSay how the legacy runtime or an existing tool already handles this problem and what is taken from it.\n" ++
  "When none was found, say so and where you looked.\n\n" ++
  "## Comparison\n\nCompare the proposal with at least " ++ toString minimumAlternatives ++
  " other alternatives using relevant evidence and costs; consider reuse or a manual approach where useful.\n\n" ++
  tableHead comparisonColumns ++ "| Proposal | | |\n" ++
  String.join ((List.range minimumAlternatives).map fun i => s!"| Alternative {i + 1} | | |\n") ++
  s!"\n## {smallerSection}\n\nName the smaller approach that was tried or considered and why it was dropped.\n\n" ++
  s!"## {rulesSection}\n\nGive one row per decision, transition or selection this design introduces or changes.\n" ++
  s!"Decisions live in Lean and concurrency in TLA+; a {handwrittenHome} row says why a model cannot hold the rule and which test remains.\n" ++
  s!"When there is none, replace the table with the line `{noRulesStatement}`\n\n" ++
  tableHead ruleColumns ++ s!"| | {homeNames} | | |\n" ++
  "\n## Recommendation\n\nExplain the choice and the assumption most likely to change it; link the original request and relevant decisions.\n\n" ++
  "## Acceptance\n\nDescribe the smallest observation or experiment that can validate the choice for its consumer.\n"

def designTemplate : String :=
  "---\nname: Design\nabout: Compare a proposal with alternatives against a concrete outcome.\nlabels: design\n---\n\n" ++ designBody

def noteTemplate : String := s!"---\n{noteKey}: {noteValue}\n---\n\n" ++ designBody

def rustSource : String :=
  "// Generated from issues/spec/Contract.lean and Emit.lean.\n" ++
  "use super::Facts;\n\n" ++
  s!"pub const COMPARISON_COLUMNS: &[&str] = {strings comparisonColumns};\n" ++
  s!"pub const PRACTICE_SECTION: &str = {quoted practiceSection};\n" ++
  s!"pub const SMALLER_SECTION: &str = {quoted smallerSection};\n" ++
  s!"pub const RULES_SECTION: &str = {quoted rulesSection};\n" ++
  s!"#[rustfmt::skip]\npub const RULE_COLUMNS: &[&str] = {strings ruleColumns};\n" ++
  s!"#[rustfmt::skip]\npub const NO_RULES: &str = {quoted noRulesStatement};\n" ++
  s!"pub const NOTE_MARKER: (&str, &str) = ({quoted noteKey}, {quoted noteValue});\n" ++
  s!"pub const NOTE_BASELINE: &str = {quoted baselineName};\n" ++
  s!"pub const NOTE_TEMPLATE: &str = {quoted noteTemplate};\n\n" ++
  "#[allow(clippy::nonminimal_bool)]\n#[rustfmt::skip]\npub fn check(facts: &Facts) -> Vec<&'static str> {\n    let mut errors = Vec::new();\n" ++
  String.join (rules.map fun rule =>
    s!"    if !({rule.rust}) \{ errors.push({quoted s!"{rule.remedy} See {rule.reference}."}); }\n") ++
  "    errors\n}\n\n" ++
  "#[allow(clippy::nonminimal_bool)]\n#[rustfmt::skip]\npub fn check_note(present: bool, listed: bool, facts: &Facts) -> Vec<&'static str> {\n    let mut errors = Vec::new();\n" ++
  String.join (noteRules.map fun rule =>
    let failed := match rule.remedy with
      | some remedy => s!"errors.push({quoted remedy});"
      | none => "errors.extend(check(facts));"
    s!"    if !({rule.rust}) \{ {failed} }\n") ++
  "    errors\n}\n"

end AcIssues
