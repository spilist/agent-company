import Rules

namespace AcDocs

open Lean

def quoted (text : String) : String := (toJson text).compress

def strings (values : List String) : String :=
  "&[" ++ String.intercalate ", " (values.map quoted) ++ "]"

def Shape.rust (shape : Shape) (path : Path) : String :=
  let value := s!"read(doc, {strings path})"
  match shape with
  | .object => s!"{value}.is_object()"
  | .array => s!"{value}.is_array()"
  | .keys allowed => s!"known_keys({value}, {strings allowed})"
  | .optional inner => s!"({value}.is_null() || {inner.rust path})"
  | .text => s!"nonempty_text({value})"
  | .choice values => s!"choice({value}, {strings values})"
  | .texts minimum => s!"texts({value}, {minimum})"
  | .suffixFree suffixes => s!"suffix_free({value}, {strings suffixes})"
  | .atMost limit => s!"at_most({value}, {limit})"

def Rule.rust (rule : Rule) : String :=
  let conditions := rule.conditions.map fun (path, value) =>
    s!"choice(read(doc, {strings path}), &[{quoted value}])"
  let active := if conditions.isEmpty then "" else String.intercalate " && " conditions ++ " && "
  s!"    if {active}!{rule.shape.rust rule.path} \{\n" ++
  s!"        errors.push(Violation::new({quoted rule.id}, {quoted rule.message}));\n    }\n"

def Profile.rust (profile : Profile) : String :=
  let absent := match profile.required with
    | none => "Vec::new()"
    | some rule => s!"vec![Violation::new({quoted rule.id}, {quoted rule.message})]"
  s!"#[rustfmt::skip]\npub fn check_{profile.name}(metadata: Option<&Value>) -> Vec<Violation> \{\n" ++
  s!"    let Some(doc) = metadata else \{ return {absent}; };\n" ++
  "    let mut errors = Vec::new();\n" ++ String.join (profile.checks.map Rule.rust) ++
  "    if let Some(items) = read(doc, &[\"relations\"]).as_array() {\n" ++
  "        for item in items {\n            errors.extend(check_relation(item));\n        }\n    }\n" ++
  "    errors\n}\n"

def relationRust : String :=
  "#[rustfmt::skip]\npub fn check_relation(doc: &Value) -> Vec<Violation> {\n" ++
  "    let mut errors = Vec::new();\n" ++ String.join (Relations.relationRules.map Rule.rust) ++
  "    errors\n}\n\n" ++
  "#[rustfmt::skip]\npub fn relation_policy(kind: &str) -> Option<(&'static str, bool, bool)> {\n    match kind {\n" ++
  String.join (Relations.vocabulary.map fun kind =>
    s!"        {quoted kind.name} => Some(({quoted kind.inverse}, {kind.transitive}, {kind.acyclic})),\n") ++
  "        _ => None,\n    }\n}\n\n" ++
  "pub fn composable(left: &RelationEdge, right: &RelationEdge) -> bool {\n" ++
  "    left.target == right.source\n        && left.kind == right.kind\n        && left.scope == right.scope\n" ++
  "        && relation_policy(&left.kind).is_some_and(|(_, transitive, _)| transitive)\n}\n\n" ++
  "pub fn forbidden_cycle(edge: &RelationEdge) -> bool {\n" ++
  "    edge.source == edge.target && relation_policy(&edge.kind).is_some_and(|(_, _, acyclic)| acyclic)\n}\n"

def lengthRust : String :=
  "#[rustfmt::skip]\npub fn length_accepts(lines: usize, record: Option<usize>) -> bool {\n" ++
  "    match record { None => lines <= 500, Some(n) => lines > 500 && lines == n }\n}\n"

def rustSource : String :=
  "// Generated from docs/spec/Rules.lean, Relations.lean and Emit.lean.\n" ++
  "use super::relations::RelationEdge;\n" ++
  "use super::{Violation, at_most, choice, known_keys, nonempty_text, read, suffix_free, texts};\n" ++
  "use serde_json::Value;\n\n" ++ String.intercalate "\n" (checkedProfiles.map Profile.rust) ++ "\n" ++ relationRust ++ "\n" ++ lengthRust

def Shape.json : Shape → Json
  | .object => Json.mkObj [("op", toJson "object")]
  | .array => Json.mkObj [("op", toJson "array")]
  | .keys allowed => Json.mkObj [("op", toJson "keys"), ("allowed", toJson allowed)]
  | .optional inner => Json.mkObj [("op", toJson "optional"), ("shape", inner.json)]
  | .text => Json.mkObj [("op", toJson "text")]
  | .choice values => Json.mkObj [("op", toJson "choice"), ("values", toJson values)]
  | .texts minimum => Json.mkObj [("op", toJson "texts"), ("minimum", toJson minimum)]
  | .suffixFree suffixes => Json.mkObj [("op", toJson "suffix_free"), ("suffixes", toJson suffixes)]
  | .atMost limit => Json.mkObj [("op", toJson "at_most"), ("limit", toJson limit)]

def Rule.json (rule : Rule) : Json := Json.mkObj [
  ("id", toJson rule.id), ("path", toJson rule.path), ("check", rule.shape.json),
  ("conditions", toJson (rule.conditions.map fun (path, value) =>
    Json.mkObj [("path", toJson path), ("equals", toJson value)])),
  ("message", toJson rule.message)]

def ir : String :=
  (Json.mkObj [("schema", toJson "ac.document-profiles/v2"),
    ("relation_rules", toJson (Relations.relationRules.map Rule.json)),
    ("vocabulary", toJson (Relations.vocabulary.map fun kind => Json.mkObj [
      ("name", toJson kind.name), ("inverse", toJson kind.inverse),
      ("transitive", toJson kind.transitive), ("acyclic", toJson kind.acyclic),
      ("meaning", toJson kind.meaning)])),
    ("profiles", toJson (checkedProfiles.map fun profile => Json.mkObj [
      ("name", toJson profile.name), ("required", toJson (profile.required.map Rule.json)),
      ("rules", toJson (profile.checks.map Rule.json))]))]).pretty ++ "\n"

def ruleRow (rule : Rule) : String :=
  let condition := if rule.conditions.isEmpty then "always" else
    String.intercalate "; " (rule.conditions.map fun (path, value) =>
      s!"{String.intercalate "." path} = {value}")
  s!"| `{rule.id}` | {condition} | {rule.message} |\n"

def formatDocument : String :=
  "Metadata is optional for ordinary documents; the ADR profile requires it and adds decision rules.\n" ++
  "These predicates are rendered from the same Lean rules used to generate the Rust checker.\n\n" ++
  String.join (profiles.map fun profile =>
    s!"## {profile.name}\n\n" ++
    (match profile.required with
      | none => "Frontmatter is optional.\n\n"
      | some rule => rule.message ++ "\n\n") ++
    "| Rule | Applies when metadata is present | Required action |\n|---|---|---|\n" ++
    String.join (profile.checks.map ruleRow) ++ "\n") ++
  "## files\n\nEvery file in a checked directory is described by its name and its size in bytes.\n\n" ++
  "| Rule | Applies to a file | Required action |\n|---|---|---|\n" ++
  String.join (fileProfile.checks.map ruleRow) ++ "\n" ++
  "Dates are checked as text; calendar validity and source truth require separate review.\n" ++
  "The checker does not grant runtime adoption authority.\n\n" ++
  "## Relations\n\n" ++
  "| Forward relation | Derived inverse | Transitive | Acyclic | Meaning |\n|---|---|---|---|---|\n" ++
  String.join (Relations.vocabulary.map fun kind =>
    s!"| `{kind.name}` | `{kind.inverse}` | {kind.transitive} | {kind.acyclic} | {kind.meaning} |\n") ++
  "\nComposition requires the same scope and matching endpoints, including fragments and revisions.\n\n" ++
  "| Rule | Applies to a declaration | Required action |\n|---|---|---|\n" ++
  String.join (Relations.relationRules.map ruleRow)

def generatedSource : String :=
  rustSource ++ s!"\npub const RULES: &str = {quoted formatDocument};\n"

end AcDocs
