import Lean

namespace AcSourceOrigin

-- Inputs are already validated, identity-bound observations; native role is not one.
inductive Origin where
  | unknown | human | internal | conflict
  deriving Repr, DecidableEq, BEq

def origins : List Origin := [.unknown, .human, .internal, .conflict]

def classify (human internal : Bool) : Origin :=
  if human then (if internal then .conflict else .human)
  else if internal then .internal else .unknown

def permitsHumanSource (human internal : Bool) : Bool :=
  classify human internal == .human

theorem unknown_is_not_human : permitsHumanSource false false = false := by decide
theorem internal_is_not_human : permitsHumanSource false true = false := by decide
theorem contradictory_is_not_human : permitsHumanSource true true = false := by decide
theorem positive_uncontradicted_human_is_eligible : permitsHumanSource true false = true := by decide
theorem internal_observation_fences_human (human : Bool) :
    permitsHumanSource human true = false := by cases human <;> decide

def Origin.name : Origin → String
  | .unknown => "Unknown" | .human => "Human" | .internal => "Internal" | .conflict => "Conflict"

def rustSource : String :=
  "// Generated from journal/spec/SourceOrigin.lean.\n" ++
  "#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]\n" ++
  "#[serde(rename_all = \"snake_case\")]\npub enum Origin {\n" ++
  String.join (origins.map fun o => "    " ++ o.name ++ ",\n") ++ "}\n\n" ++
  "pub fn classify(human: bool, internal: bool) -> Origin {\n    match (human, internal) {\n" ++
  String.join ([false, true].flatMap fun h => [false, true].map fun i =>
    s!"        ({h}, {i}) => Origin::{(classify h i).name},\n") ++
  "    }\n}\n\n" ++
  "pub fn permits_human_source(human: bool, internal: bool) -> bool {\n    match (human, internal) {\n" ++
  String.join ([false, true].flatMap fun h => [false, true].map fun i =>
    s!"        ({h}, {i}) => {permitsHumanSource h i},\n") ++
  "    }\n}\n"

end AcSourceOrigin
