import Contract
import Lean
namespace AcJournal

def Phase.name : Phase → String
  | .ready => "Ready" | .running => "Running" | .waiting => "Waiting"
  | .reported => "Reported" | .accepted => "Accepted" | .cancelled => "Cancelled"

def Action.name : Action → String
  | .claim => "Claim" | .report => "Report" | .wait => "Wait" | .accept => "Accept"
  | .reject => "Reject" | .cancel => "Cancel" | .revise => "Revise"

def Guard.name : Guard → String
  | .mission => "mission" | .owner => "owner" | .consumer => "consumer"
  | .report => "report" | .evidence => "evidence"

def Guard.meaning : Guard → String
  | .mission => "The expected mission revision must match the current mission."
  | .owner => "The actor and sortie must match the current owner and generation."
  | .consumer => "The actor must be the consumer named in the current task revision."
  | .report => "The assessment must name the latest delivered report for this sortie and both current revisions."
  | .evidence => "Evidence must contain at least one nonblank reference and observation."

def guards : List Guard := [.mission, .owner, .consumer, .report, .evidence]

def rustEnum (name : String) (variants : List String) : String :=
  "#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]\n" ++
  "#[serde(rename_all = \"snake_case\")]\npub enum " ++ name ++ " {\n" ++
  String.join (variants.map fun s => "    " ++ s ++ ",\n") ++ "}\n\n"

def readable : String :=
  "Journal mutations check the expected task revision, sortie generation and mission revision inside the committing transaction.\n\n" ++
  "| Action | Allowed phases | Result | Required facts |\n|---|---|---|---|\n" ++
  String.join (rules.map fun r =>
    "| " ++ r.action.name ++ " | " ++ String.intercalate ", " (r.phases.map Phase.name) ++
    " | " ++ r.into.name ++ (if r.revision then "; increment revision" else "") ++
    (if r.generation then "; increment generation" else "") ++
    (if r.clearOwner then "; clear current sortie" else "") ++ " | " ++
    String.intercalate ", " (r.guards.map Guard.name) ++ " |\n") ++ "\n" ++
  String.join (guards.map fun g => "- " ++ g.meaning ++ "\n")


def rustSource : String :=
  "// Generated from journal/spec/Contract.lean and Emit.lean.\n" ++
  "pub const RULES: &str = " ++ (Lean.Json.str readable).compress ++ ";\n\n" ++
  rustEnum "Phase" (phases.map Phase.name) ++ rustEnum "Action" (actions.map Action.name) ++
  "#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]\n" ++
  "#[serde(deny_unknown_fields)]\npub struct State {\n    pub phase: Phase,\n    pub revision: u64,\n    pub generation: u64,\n}\n\n" ++
  "#[derive(Default)]\npub struct Facts {\n" ++
  String.join (guards.map fun g => "    pub " ++ g.name ++ ": bool,\n") ++ "}\n\n" ++
  "pub struct Transition {\n    pub state: State,\n    pub clear_owner: bool,\n}\n\n" ++
  "#[rustfmt::skip]\npub fn transition(state: State, action: Action, revision: u64, generation: u64, facts: Facts) -> Result<Transition, &'static str> {\n" ++
  "    if state.revision != revision || state.generation != generation {\n        return Err(\"Expected task revision and generation must match; read the task before issuing a new command.\");\n    }\n" ++
  "    let (phase, advance_revision, advance_generation, clear_owner) = match action {\n" ++
  String.join (rules.map fun r =>
    "        Action::" ++ r.action.name ++ " => {\n" ++
    "            if !matches!(state.phase, " ++ String.intercalate " | " (r.phases.map fun p => "Phase::" ++ p.name) ++ ") {\n" ++
    "                return Err(\"The task phase must allow " ++ r.action.name.toLower ++ "; inspect journal rules.\");\n            }\n" ++
    String.join (r.guards.map fun g =>
      "            if !facts." ++ g.name ++ " {\n                return Err(\"" ++ g.meaning ++ "\");\n            }\n") ++
    "            (Phase::" ++ r.into.name ++ s!", {r.revision}, {r.generation}, {r.clearOwner})\n        " ++ "}\n") ++
  "    };\n    Ok(Transition {\n        state: State {\n            phase,\n" ++
  "            revision: state.revision.checked_add(u64::from(advance_revision)).ok_or(\"Task revision exhausted\")?,\n" ++
  "            generation: state.generation.checked_add(u64::from(advance_generation)).ok_or(\"Sortie generation exhausted\")?,\n" ++
  "        },\n        clear_owner,\n    })\n}\n"


def tlaSet (values : List String) : String :=
  "{" ++ String.intercalate ", " (values.map fun v => "\"" ++ v.toLower ++ "\"") ++ "}"

def tlaBool (value : Bool) := if value then "TRUE" else "FALSE"

def tlaSource : String :=
  "---- MODULE JournalRules ----\n" ++
  "Actions == " ++ tlaSet (actions.map Action.name) ++ "\n" ++
  "Phases == " ++ tlaSet (phases.map Phase.name) ++ "\n" ++
  "Rules == [a \\in Actions |-> CASE\n" ++
  String.intercalate "\n  [] " (rules.map fun r =>
    "    a = \"" ++ r.action.name.toLower ++ "\" ->\n" ++
    "      [phases |-> " ++ tlaSet (r.phases.map Phase.name) ++
    ", phase |-> \"" ++ r.into.name.toLower ++ "\", guards |-> " ++ tlaSet (r.guards.map Guard.name) ++
    ", revision |-> " ++ tlaBool r.revision ++ ", generation |-> " ++ tlaBool r.generation ++
    ", clearOwner |-> " ++ tlaBool r.clearOwner ++ "]") ++ "]\n====\n"

end AcJournal
