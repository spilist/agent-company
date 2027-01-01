import Contract
import Translate
namespace AcJournal

def Phase.name : Phase → String
  | .ready => "Ready" | .running => "Running" | .waiting => "Waiting"
  | .reported => "Reported" | .accepted => "Accepted" | .cancelled => "Cancelled"

def Action.name : Action → String
  | .claim => "Claim" | .report => "Report" | .wait => "Wait" | .handback => "Handback" | .accept => "Accept"
  | .reject => "Reject" | .cancel => "Cancel" | .revise => "Revise" | .resume => "Resume"

def Guard.name : Guard → String
  | .mission => "mission" | .owner => "owner" | .consumer => "consumer"
  | .report => "report" | .evidence => "evidence" | .counterexample => "counterexample"
  | .released => "released" | .unheld => "unheld" | .other => "other"

def Guard.meaning : Guard → String
  | .mission => "The expected mission revision must match the current mission."
  | .owner => "The actor and sortie must match the current owner and generation."
  | .consumer => "The actor must be the consumer named in the current task revision; when that consumer held the main role, only the current main, and a main that inherits the seat not for a report it delivered itself."
  | .report => "The assessment must name the latest delivered report for this sortie and both current revisions."
  | .evidence => "Evidence must contain at least one nonblank reference and observation."
  | .counterexample => "Accept requires an evidence observation starting with 'Counterexample: <wrong outcome>' followed on the next line by 'Ruled out by <observed result>'. Match each numbered counterexample in the current requirements or name one if none is specified."
  | .released => "A waiting task resumes only when its latest wait names prerequisite tasks in after and each, with those of every earlier wait of the sortie, is accepted with the requirements, consumer and mission revision it had when named; otherwise its owner continues it, or main reassigns it; a wait without a recorded counterpart is a handback to ready."
  | .unheld => "A wait that names prerequisite tasks in after holds its sortie until each is accepted with the requirements, consumer and mission revision it had when named; until then its owner may wait again but not report."
  | .other => "The claimant is not the member whose unrecorded handback returned this task at the current revision; another member takes it, or a task revision reopens it."

def guards : List Guard := [.mission, .owner, .consumer, .report, .evidence, .counterexample, .released, .unheld, .other]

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


/-- The word a refusal names an action by. -/
def Action.word : Action → String
  | .claim => "claim" | .report => "report" | .wait => "wait" | .handback => "handback" | .accept => "accept"
  | .reject => "reject" | .cancel => "cancel" | .revise => "revise" | .resume => "resume"

#guard actions.all fun action => action.word == action.name.toLower

/-- What the actor is told when a command is refused. -/
def Refusal.message (refused : Refusal) (action : Action) : String :=
  match refused with
  | .tokens => "Expected task revision and generation must match; read the task before issuing a new command."
  | .phase => "The task phase must allow " ++ action.word ++ "; inspect journal rules."
  | .guard missing => missing.meaning
  | .revision => "Task revision exhausted"
  | .generation => "Sortie generation exhausted"

rust_module translated where
  emit_type Phase "#[derive(serde::Serialize, serde::Deserialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_type Action "#[derive(serde::Serialize, serde::Deserialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_type Guard
  emit_facts Guard
  emit_fn addressed
  emit_fn counterexamplesCovered
  emit_fn prerequisitesMet
  emit_type Rule
  emit_fn Action.rule
  emit_fn waitAction
  emit_type State "#[derive(Copy, serde::Serialize, serde::Deserialize)]\n#[serde(deny_unknown_fields)]"
  emit_fn limit
  emit_fn bump
  emit_fn tokensMatch
  emit_fn advance
  emit_type Refusal
  emit_fn firstMissing
  emit_fn refusal
  emit_fn Guard.meaning
  emit_fn Action.word
  emit_fn Refusal.message
  emit_fn finished
  emit_fn workFinished
  emit_type GoalOutcome "#[derive(serde::Serialize, serde::Deserialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_fn goalClosed
  emit_fn wipRoom
  emit_fn recoverWorkerRoute

def rustSource : String :=
  "// Generated from journal/spec/Contract.lean and Emit.lean.\n" ++
  "pub const RULES: &str = " ++ (Lean.Json.str readable).compress ++ ";\n\n" ++ translated.rust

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
