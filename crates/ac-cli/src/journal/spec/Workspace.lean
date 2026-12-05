import Lean
namespace AcWorkspace

inductive Action where
  | register | open | comment | assign | take | report | wait | assess | revise | cancel | acknowledge | propose | publish
  deriving Repr, DecidableEq, BEq

inductive Guard where
  | controller | commander | session | assigned | participant | current | accepted | proposal | previous
  deriving Repr, DecidableEq, BEq

def actions : List Action := [.register, .open, .comment, .assign, .take, .report, .wait, .assess, .revise, .cancel, .acknowledge, .propose, .publish]
def guards : List Guard := [.controller, .commander, .session, .assigned, .participant, .current, .accepted, .proposal, .previous]

def required : Action → List Guard
  | .register => [.controller]
  | .open | .assign | .assess | .revise | .cancel => [.commander]
  | .comment => [.participant]
  | .propose => [.participant, .current, .accepted, .previous]
  | .publish => [.commander, .current, .accepted, .proposal, .previous]
  | .take | .report | .wait | .acknowledge => [.session, .assigned]

def allowed (action : Action) (facts : Guard → Bool) : Bool :=
  (facts .controller || facts .commander || facts .session) && (required action).all facts

theorem successful_checks_required (action : Action) (facts : Guard → Bool)
    (h : allowed action facts = true) (guard : Guard) (needed : guard ∈ required action) :
    facts guard = true := by
  exact List.all_eq_true.mp (Bool.and_eq_true_iff.mp h).2 guard needed

theorem assessment_requires_commander (facts : Guard → Bool) (h : allowed .assess facts = true) :
    facts .commander = true := by
  exact successful_checks_required .assess facts h .commander (by simp [required])

theorem pickup_requires_assignment (facts : Guard → Bool) (h : allowed .take facts = true) :
    facts .session = true ∧ facts .assigned = true := by
  exact ⟨successful_checks_required .take facts h .session (by simp [required]),
    successful_checks_required .take facts h .assigned (by simp [required])⟩

theorem anonymous_denied (action : Action) (facts : Guard → Bool)
    (controller : facts .controller = false) (commander : facts .commander = false)
    (session : facts .session = false) : allowed action facts = false := by
  simp [allowed, controller, commander, session]

theorem publication_requires_reviewed_current_proposal (facts : Guard → Bool)
    (h : allowed .publish facts = true) :
    facts .commander = true ∧ facts .current = true ∧ facts .accepted = true ∧
    facts .proposal = true ∧ facts .previous = true := by
  exact ⟨successful_checks_required .publish facts h .commander (by simp [required]),
    successful_checks_required .publish facts h .current (by simp [required]),
    successful_checks_required .publish facts h .accepted (by simp [required]),
    successful_checks_required .publish facts h .proposal (by simp [required]),
    successful_checks_required .publish facts h .previous (by simp [required])⟩

def Action.name : Action → String
  | .register => "Register" | .open => "Open" | .comment => "Comment" | .assign => "Assign"
  | .take => "Take" | .report => "Report" | .wait => "Wait" | .assess => "Assess"
  | .revise => "Revise" | .cancel => "Cancel" | .acknowledge => "Acknowledge"
  | .propose => "Propose" | .publish => "Publish"

def Guard.name : Guard → String
  | .controller => "controller" | .commander => "commander"
  | .session => "session" | .assigned => "assigned" | .participant => "participant"
  | .current => "current" | .accepted => "accepted" | .proposal => "proposal" | .previous => "previous"

def Action.fields : Action → List (String × String)
  | .register => [("session", "String"), ("engine", "super::types::Engine"), ("provider_session", "String"), ("label", "String")]
  | .open => [("title", "String"), ("body", "String"), ("requirements", "String"), ("session", "String")]
  | .comment => [("task", "String"), ("body", "String")]
  | .assign => [("task", "String"), ("expected", "crate::journal::Expected"), ("session", "String"), ("reason", "String")]
  | .take => [("task", "String"), ("expected", "crate::journal::Expected")]
  | .report => [("task", "String"), ("expected", "crate::journal::Expected"), ("sortie", "String"), ("summary", "String"), ("evidence", "Vec<crate::journal::Evidence>")]
  | .wait => [("task", "String"), ("expected", "crate::journal::Expected"), ("sortie", "String"), ("reason", "String"), ("resume_when", "String"), ("uncertain", "bool")]
  | .assess => [("task", "String"), ("expected", "crate::journal::Expected"), ("report", "String"), ("verdict", "crate::journal::Verdict"), ("summary", "String"), ("evidence", "Vec<crate::journal::Evidence>")]
  | .revise => [("task", "String"), ("expected", "crate::journal::Expected"), ("title", "String"), ("requirements", "String"), ("reason", "String")]
  | .cancel => [("task", "String"), ("expected", "crate::journal::Expected"), ("reason", "String")]
  | .acknowledge => [("task", "String"), ("comment", "String")]
  | .propose => [("task", "String"), ("expected", "crate::journal::Expected"), ("report", "String"), ("previous", "Option<String>"), ("title", "String"), ("markdown", "String")]
  | .publish => [("task", "String"), ("expected", "crate::journal::Expected"), ("proposal", "String")]

def rustCommands : String :=
  "#[derive(Debug, serde::Deserialize, serde::Serialize)]\n" ++
  "#[serde(tag = \"operation\", rename_all = \"snake_case\", deny_unknown_fields)]\n" ++
  "pub enum Command {\n" ++ String.join (actions.map fun a =>
    "    " ++ a.name ++ " {\n" ++ String.join (a.fields.map fun (name, type) => "        " ++ name ++ ": " ++ type ++ ",\n") ++ "    },\n") ++ "}\n\n" ++
  "impl Command {\n    pub fn action(&self) -> Action {\n        match self {\n" ++
  String.join (actions.map fun a => "            Self::" ++ a.name ++ " { .. } => Action::" ++ a.name ++ ",\n") ++
  "        }\n    }\n    pub fn task(&self) -> Option<&str> {\n        match self {\n" ++
  String.join (actions.map fun a => "            Self::" ++ a.name ++
    (if a.fields.any (fun f => f.1 == "task") then " { task, .. } => Some(task),\n" else " { .. } => None,\n")) ++
  "        }\n    }\n}\n"

def readable : String :=
  "Workspace authority is checked inside the journal transaction.\n\n" ++
  "| Operation | Required authority facts |\n|---|---|\n" ++
  String.join (actions.map fun a => "| " ++ a.name.toLower ++ " | " ++ String.intercalate ", " ((required a).map Guard.name) ++ " |\n") ++
  "\nThe controller registers sessions. The authenticated browser is commander. A worker identifies its registered session through the trusted local CLI. Participant means commander or the currently assigned session. Existing journal revision, generation, owner and consumer checks also apply.\n"

def rustSource : String :=
  "// Generated from journal/spec/Workspace.lean.\n" ++
  "pub const RULES: &str = " ++ (Lean.Json.str readable).compress ++ ";\n\n" ++
  "#[derive(Clone, Copy)]\npub enum Action {\n" ++
  String.join (actions.map fun a => "    " ++ a.name ++ ",\n") ++ "}\n\n" ++
  "#[derive(Default)]\npub struct Facts {\n" ++
  String.join (guards.map fun g => "    pub " ++ g.name ++ ": bool,\n") ++ "}\n\n" ++
  "#[rustfmt::skip]\npub fn allowed(action: Action, facts: Facts) -> bool {\n" ++
  "    (facts.controller || facts.commander || facts.session) && match action {\n" ++
  String.join (actions.map fun a => "        Action::" ++ a.name ++ " => " ++
    (if (required a).isEmpty then "true" else String.intercalate " && " ((required a).map fun g => "facts." ++ g.name)) ++ ",\n") ++
  "    }\n}\n\n" ++ rustCommands

end AcWorkspace
