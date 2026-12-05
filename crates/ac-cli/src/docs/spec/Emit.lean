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
  | .text => s!"nonempty_text({value})"
  | .choice values => s!"choice({value}, {strings values})"
  | .texts minimum => s!"texts({value}, {minimum})"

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
  "    errors\n}\n"

def rustSource : String :=
  "use super::{Violation, choice, nonempty_text, read, texts};\n" ++
  "use serde_json::Value;\n\n" ++ String.intercalate "\n" (profiles.map Profile.rust)

def Shape.json : Shape → Json
  | .object => Json.mkObj [("op", toJson "object")]
  | .text => Json.mkObj [("op", toJson "text")]
  | .choice values => Json.mkObj [("op", toJson "choice"), ("values", toJson values)]
  | .texts minimum => Json.mkObj [("op", toJson "texts"), ("minimum", toJson minimum)]

def Rule.json (rule : Rule) : Json := Json.mkObj [
  ("id", toJson rule.id), ("path", toJson rule.path), ("check", rule.shape.json),
  ("conditions", toJson (rule.conditions.map fun (path, value) =>
    Json.mkObj [("path", toJson path), ("equals", toJson value)])),
  ("message", toJson rule.message)]

def ir : String :=
  (Json.mkObj [("schema", toJson "ac.document-profiles/v2"),
    ("profiles", toJson (profiles.map fun profile => Json.mkObj [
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
  "Dates are checked as text; calendar validity and source truth require separate review.\n" ++
  "The checker does not grant runtime adoption authority.\n"

end AcDocs
