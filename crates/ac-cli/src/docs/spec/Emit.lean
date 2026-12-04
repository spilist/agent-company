import Rules

namespace AcDocs

open Lean

def quoted (text : String) : String := (toJson text).compress

def strings (values : List String) : String :=
  "&[" ++ String.intercalate ", " (values.map quoted) ++ "]"

def Shape.rust (shape : Shape) (path : Path) : String :=
  let value := s!"read(doc, {strings path})"
  match shape with
  | .text => s!"nonempty_text({value})"
  | .choice values => s!"choice({value}, {strings values})"
  | .natural minimum maximum => s!"natural({value}, {minimum}, {maximum})"
  | .texts minimum => s!"texts({value}, {minimum})"

def Rule.rust (rule : Rule) : String :=
  let conditions := rule.conditions.map fun (path, value) =>
    s!"choice(read(doc, {strings path}), &[{quoted value}])"
  let active := if conditions.isEmpty then "" else String.intercalate " && " conditions ++ " && "
  s!"    if {active}!{rule.shape.rust rule.path} \{\n" ++
  s!"        errors.push(Violation::new({quoted rule.id}, {quoted rule.message}));\n    }\n"

def rustSource : String :=
  "use super::{Violation, choice, natural, nonempty_text, read, texts};\n" ++
  "use serde_json::Value;\n\n#[rustfmt::skip]\npub fn check(doc: &Value) -> Vec<Violation> {\n" ++
  "    let mut errors = Vec::new();\n" ++ String.join (rules.map Rule.rust) ++
  "    errors\n}\n"

def Shape.json : Shape → Json
  | .text => Json.mkObj [("op", toJson "text")]
  | .choice values => Json.mkObj [("op", toJson "choice"), ("values", toJson values)]
  | .natural minimum maximum => Json.mkObj [
      ("op", toJson "natural"), ("minimum", toJson minimum), ("maximum", toJson maximum)]
  | .texts minimum => Json.mkObj [("op", toJson "texts"), ("minimum", toJson minimum)]

def Rule.json (rule : Rule) : Json := Json.mkObj [
  ("id", toJson rule.id), ("path", toJson rule.path), ("check", rule.shape.json),
  ("conditions", toJson (rule.conditions.map fun (path, value) =>
    Json.mkObj [("path", toJson path), ("equals", toJson value)])),
  ("message", toJson rule.message)]

def ir : String :=
  (Json.mkObj [("schema", toJson "ac.document-rules/v1"),
    ("rules", toJson (rules.map Rule.json))]).pretty ++ "\n"

def ruleRow (rule : Rule) : String :=
  let condition := if rule.conditions.isEmpty then "always" else
    String.intercalate "; " (rule.conditions.map fun (path, value) =>
      s!"{String.intercalate "." path} = {value}")
  s!"| `{rule.id}` | {condition} | {rule.message} |\n"

def formatDocument : String :=
  "---\nschema: ac.document/v1\nid: document-format\nkind: reference\n" ++
  "title: Document frontmatter rules\nrevision: 1\nsources:\n" ++
  "  - ../crates/ac-cli/src/docs/spec/Rules.lean\n---\n\n# Document frontmatter rules\n\n" ++
  "Generated from the Lean rule definitions; regenerate instead of editing this file.\n" ++
  "These rules apply to repository documents under `docs/`.\n" ++
  "A document begins with YAML between two lines containing `---`.\n" ++
  "Use stable IDs, increment revision when an existing document changes, and keep source references.\n" ++
  "The checker validates the following metadata predicates, not historical revision increments or the truth of a decision.\n\n" ++
  "| Rule | Applies when | Required action |\n|---|---|---|\n" ++
  String.join (rules.map ruleRow) ++ "\n" ++
  "Unknown fields are currently permitted; aliases and discussion_decisions are optional metadata.\n" ++
  "Date values are checked as nonempty text; calendar validity is not yet checked.\n" ++
  "The CLI separately checks duplicate IDs across the selected documents and parses YAML.\n" ++
  "Reference resolution, authority, body content, and the substance of alternatives remain outside this checker.\n" ++
  "An accepted repository ADR records a design decision; it does not perform runtime policy adoption.\n" ++
  "See the [verification boundary](../crates/ac-cli/src/docs/README.md) for proofs and remaining trust assumptions.\n"

end AcDocs
