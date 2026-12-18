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
  "State the required consumer outcome, constraints and proof obligation. Even for test-only changes, trace the rule to execution through generation or checked correspondence.\n\n" ++
  s!"## {practiceSection}\n\nStart with the existing implementation, what you can reuse and what that lets you delete.\n" ++
  "If reuse fails, show the gap or where you looked and found nothing.\n\n" ++
  "## Comparison\n\nCompare the proposal with at least " ++ toString minimumAlternatives ++
  " other alternatives on evidence and cost, evaluating reuse first.\n\n" ++
  tableHead comparisonColumns ++ "| Proposal | | |\n" ++
  String.join ((List.range minimumAlternatives).map fun i => s!"| Alternative {i + 1} | | |\n") ++
  s!"\n## {smallerSection}\n\nName the smaller approach that was tried or considered and why it was dropped.\n\n" ++
  s!"## {rulesSection}\n\nGive one row per new or changed decision, transition or selection.\n" ++
  s!"Name the Lean theorem for a decision or the TLA+ property and bounds for concurrency. For {handwrittenHome}, explain the model gap and name the test.\n" ++
  s!"When there is none, replace the table with the line `{noRulesStatement}`\n\n" ++
  tableHead ruleColumns ++ s!"| | {homeNames} | | |\n" ++
  "\n## Recommendation\n\nExplain the choice and the assumption most likely to change it. Link the original request and relevant decisions.\n\n" ++
  "## Acceptance\n\nWhich violation of the original request could still pass? Remove covered checks and show what catches the same fault before and after.\nFor each retained or new handwritten test, show the smallest real execution that exposes a fault the others miss.\n"

def designTemplate : String :=
  "---\nname: Design\nabout: Compare a proposal with alternatives against a concrete outcome.\nlabels: design\n---\n\n" ++ designBody

def noteTemplate : String := s!"---\n{noteKey}: {noteValue}\n---\n\n" ++ designBody

def rustSource : String :=
  "// Generated from issues/spec/Contract.lean and Emit.lean.\n" ++
  s!"pub const COMPARISON_COLUMNS: &[&str] = {strings comparisonColumns};\n" ++
  s!"pub const PRACTICE_SECTION: &str = {quoted practiceSection};\n" ++
  s!"pub const SMALLER_SECTION: &str = {quoted smallerSection};\n" ++
  s!"pub const RULES_SECTION: &str = {quoted rulesSection};\n" ++
  s!"#[rustfmt::skip]\npub const RULE_COLUMNS: &[&str] = {strings ruleColumns};\n" ++
  s!"#[rustfmt::skip]\npub const NO_RULES: &str = {quoted noRulesStatement};\n" ++
  s!"pub const NOTE_MARKER: (&str, &str) = ({quoted noteKey}, {quoted noteValue});\n" ++
  s!"pub const NOTE_BASELINE: &str = {quoted baselineName};\n" ++
  s!"pub const NOTE_TEMPLATE: &str = {quoted noteTemplate};\n\n"

end AcIssues
