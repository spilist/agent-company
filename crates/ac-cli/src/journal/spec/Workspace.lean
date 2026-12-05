import Lean
namespace AcWorkspace

inductive Action where
  | register | grant | revoke | open | discuss | context | comment | assign | take
  | report | wait | assess | revise | cancel | acknowledge | propose | review | dispose | publish
  deriving Repr, DecidableEq, BEq

inductive Guard where
  | authenticated | commander | session | participant | create | work | manage | assess
  | publish | routed | basis | covered | previous | proposal | reviewed
  deriving Repr, DecidableEq, BEq

inductive Capability where
  | create | work | manage | assess | publish
  deriving Repr, DecidableEq, BEq

def actions : List Action := [.register, .grant, .revoke, .open, .discuss, .context, .comment,
  .assign, .take, .report, .wait, .assess, .revise, .cancel, .acknowledge, .propose, .review, .dispose, .publish]
def guards : List Guard := [.authenticated, .commander, .session, .participant, .create, .work,
  .manage, .assess, .publish, .routed, .basis, .covered, .previous, .proposal, .reviewed]
def capabilities : List Capability := [.create, .work, .manage, .assess, .publish]

def required : Action → List Guard
  | .register | .grant | .revoke => [.commander]
  | .open | .discuss => [.create]
  | .context | .assign | .revise | .cancel => [.manage]
  | .comment | .acknowledge => [.participant]
  | .review => [.participant, .proposal]
  | .dispose => [.publish, .proposal]
  | .assess => [.assess]
  | .propose => [.participant, .basis, .covered, .previous]
  | .publish => [.publish, .basis, .covered, .proposal, .previous, .reviewed]
  | .take | .report | .wait => [.session, .work, .routed]

def allowed (action : Action) (facts : Guard → Bool) : Bool :=
  facts .authenticated && (required action).all facts

def granted (actor scope capability revoked : Bool) : Bool :=
  actor && scope && capability && !revoked

def reviewEligible (subject independent complete available disposed blockers : Bool) : Bool :=
  subject && independent && complete && available && disposed && !blockers

def reviewReady (required eligible : Nat) (blockers : Bool) : Bool :=
  required ≤ 2 && eligible ≥ required && !blockers

theorem successful_checks_required (action : Action) (facts : Guard → Bool)
    (h : allowed action facts = true) (guard : Guard) (needed : guard ∈ required action) :
    facts guard = true := by
  exact List.all_eq_true.mp (Bool.and_eq_true_iff.mp h).2 guard needed

theorem successful_requires_identity (action : Action) (facts : Guard → Bool)
    (h : allowed action facts = true) : facts .authenticated = true := by
  exact (Bool.and_eq_true_iff.mp h).1

theorem assessment_requires_authority (facts : Guard → Bool) (h : allowed .assess facts = true) :
    facts .assess = true := successful_checks_required .assess facts h .assess (by simp [required])

theorem a_session_alone_cannot_assess (facts : Guard → Bool) (noGrant : facts .assess = false) :
    allowed .assess facts = false := by simp [allowed, required, noGrant]

theorem revoked_grant_denied (actor scope capability : Bool) : granted actor scope capability true = false := by
  simp [granted]

theorem grant_requires_scope (actor capability revoked : Bool) : granted actor false capability revoked = false := by
  simp [granted]

theorem grant_changes_require_commander (facts : Guard → Bool)
    (h : allowed .grant facts = true ∨ allowed .revoke facts = true) : facts .commander = true := by
  cases h with
  | inl h => exact successful_checks_required .grant facts h .commander (by simp [required])
  | inr h => exact successful_checks_required .revoke facts h .commander (by simp [required])

theorem publication_requires_current_covered_authorized_reviewed_proposal (facts : Guard → Bool)
    (h : allowed .publish facts = true) :
    facts .publish = true ∧ facts .basis = true ∧ facts .covered = true ∧
    facts .proposal = true ∧ facts .previous = true ∧ facts .reviewed = true := by
  exact ⟨successful_checks_required .publish facts h .publish (by simp [required]),
    successful_checks_required .publish facts h .basis (by simp [required]),
    successful_checks_required .publish facts h .covered (by simp [required]),
    successful_checks_required .publish facts h .proposal (by simp [required]),
    successful_checks_required .publish facts h .previous (by simp [required]),
    successful_checks_required .publish facts h .reviewed (by simp [required])⟩

theorem unknown_review_never_eligible (subject independent disposed blockers : Bool) :
    reviewEligible subject independent false false disposed blockers = false := by simp [reviewEligible]

theorem changed_subject_never_eligible (independent complete available disposed blockers : Bool) :
    reviewEligible false independent complete available disposed blockers = false := by simp [reviewEligible]

theorem required_review_count (required eligible : Nat) (blockers : Bool) (h : reviewReady required eligible blockers = true) :
    eligible ≥ required := by
  exact of_decide_eq_true (Bool.and_eq_true_iff.mp (Bool.and_eq_true_iff.mp h).1).2

theorem unresolved_review_blocks (required eligible : Nat) : reviewReady required eligible true = false := by
  simp [reviewReady]

theorem delegated_publication_witness :
    allowed .publish (fun g => g != .commander) = true := by decide

theorem delegated_assessment_witness :
    allowed .assess (fun g => g != .commander) = true := by decide

theorem a_session_alone_cannot_publish (facts : Guard → Bool) (noGrant : facts .publish = false) :
    allowed .publish facts = false := by simp [allowed, required, noGrant]

theorem routine_summary_without_independent_review : reviewReady 0 0 false = true := by decide

def Action.name : Action → String
  | .register => "Register" | .grant => "Grant" | .revoke => "Revoke" | .open => "Open"
  | .discuss => "Discuss" | .context => "Context" | .comment => "Comment" | .assign => "Assign"
  | .take => "Take" | .report => "Report" | .wait => "Wait" | .assess => "Assess"
  | .revise => "Revise" | .cancel => "Cancel" | .acknowledge => "Acknowledge"
  | .propose => "Propose" | .review => "Review" | .dispose => "Dispose" | .publish => "Publish"

def Guard.name : Guard → String
  | .authenticated => "authenticated" | .commander => "commander" | .session => "session"
  | .participant => "participant" | .create => "create" | .work => "work" | .manage => "manage"
  | .assess => "assess" | .publish => "publish" | .routed => "routed" | .basis => "basis"
  | .covered => "covered" | .previous => "previous" | .proposal => "proposal" | .reviewed => "reviewed"

def Capability.name : Capability → String
  | .create => "Create" | .work => "Work" | .manage => "Manage" | .assess => "Assess" | .publish => "Publish"

def Action.fields : Action → List (String × String)
  | .register => [("session", "String"), ("engine", "super::types::Engine"), ("provider_session", "String"), ("label", "String")]
  | .grant => [("session", "String"), ("scope", "super::types::Scope"), ("capabilities", "Vec<Capability>"), ("source", "crate::journal::Source"), ("reason", "String")]
  | .revoke => [("grant", "String"), ("reason", "String")]
  | .open => [("title", "String"), ("body", "String"), ("requirements", "String"), ("session", "Option<String>"), ("consumer", "String")]
  | .discuss => [("target", "super::types::Target"), ("body", "String"), ("session", "Option<String>")]
  | .context => [("thread", "String"), ("revision", "u64"), ("target", "super::types::Target"), ("reason", "String")]
  | .comment => [("thread", "String"), ("body", "String")]
  | .assign => [("thread", "String"), ("generation", "u64"), ("expected", "Option<crate::journal::Expected>"), ("session", "Option<String>"), ("reason", "String")]
  | .take => [("task", "String"), ("expected", "crate::journal::Expected")]
  | .report => [("task", "String"), ("expected", "crate::journal::Expected"), ("sortie", "String"), ("summary", "String"), ("evidence", "Vec<crate::journal::Evidence>")]
  | .wait => [("task", "String"), ("expected", "crate::journal::Expected"), ("sortie", "String"), ("reason", "String"), ("resume_when", "String"), ("uncertain", "bool")]
  | .assess => [("task", "String"), ("expected", "crate::journal::Expected"), ("report", "String"), ("verdict", "crate::journal::Verdict"), ("summary", "String"), ("evidence", "Vec<crate::journal::Evidence>")]
  | .revise => [("task", "String"), ("expected", "crate::journal::Expected"), ("title", "String"), ("requirements", "String"), ("consumer", "String"), ("reason", "String")]
  | .cancel => [("task", "String"), ("expected", "crate::journal::Expected"), ("reason", "String")]
  | .acknowledge => [("thread", "String"), ("comment", "String")]
  | .propose => [("thread", "String"), ("basis", "super::wiki::Basis"), ("title", "String"), ("markdown", "String"), ("critique", "super::wiki::Critique")]
  | .review => [("thread", "String"), ("proposal", "String"), ("review", "super::wiki::Review")]
  | .dispose => [("thread", "String"), ("review", "String"), ("dispositions", "Vec<super::wiki::Disposition>")]
  | .publish => [("thread", "String"), ("proposal", "String"), ("digest", "String")]

def rustCommands : String :=
  "#[derive(Debug, serde::Deserialize, serde::Serialize)]\n" ++
  "#[serde(tag = \"operation\", rename_all = \"snake_case\", deny_unknown_fields)]\n" ++
  "pub enum Command {\n" ++ String.join (actions.map fun a =>
    "    " ++ a.name ++ " {\n" ++ String.join (a.fields.map fun (name, type) => "        " ++ name ++ ": " ++ type ++ ",\n") ++ "    },\n") ++ "}\n\n" ++
  "impl Command {\n    pub fn action(&self) -> Action {\n        match self {\n" ++
  String.join (actions.map fun a => "            Self::" ++ a.name ++ " { .. } => Action::" ++ a.name ++ ",\n") ++
  "        }\n    }\n    pub fn thread(&self) -> Option<&str> {\n        match self {\n" ++
  String.join (actions.map fun a =>
    let field := if a.fields.any (fun f => f.1 == "thread") then "thread" else "task"
    "            Self::" ++ a.name ++
    (if a.fields.any (fun f => f.1 == field) then " { " ++ field ++ ", .. } => Some(" ++ field ++ "),\n" else " { .. } => None,\n")) ++
  "        }\n    }\n}\n"

def readable : String :=
  "Workspace mutations require an authenticated actor and check delegated authority inside the committing transaction.\n\n" ++
  "| Operation | Required facts |\n|---|---|\n" ++
  String.join (actions.map fun a => "| " ++ a.name.toLower ++ " | " ++ String.intercalate ", " ((required a).map Guard.name) ++ " |\n") ++
  "\nOnly the commander changes grants. Registered participants can contribute without adopting decisions. Capability, scope and revocation are distinct from identity and routing. Existing journal consumer, revision, generation and owner checks still apply. Publication repeats coverage, authority and review checks during recovery. External review provenance is recorded, not cryptographically attested.\n"

def rustSource : String :=
  "// Generated from journal/spec/Workspace.lean.\n" ++
  "pub const RULES: &str = " ++ (Lean.Json.str readable).compress ++ ";\n\n" ++
  "#[derive(Clone, Copy)]\npub enum Action {\n" ++
  String.join (actions.map fun a => "    " ++ a.name ++ ",\n") ++ "}\n\n" ++
  "#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]\n#[serde(rename_all = \"snake_case\")]\npub enum Capability {\n" ++
  String.join (capabilities.map fun c => "    " ++ c.name ++ ",\n") ++ "}\n\n" ++
  "#[derive(Default)]\npub struct Facts {\n" ++
  String.join (guards.map fun g => "    pub " ++ g.name ++ ": bool,\n") ++ "}\n\n" ++
  "#[rustfmt::skip]\npub fn allowed(action: Action, facts: Facts) -> bool {\n" ++
  "    facts.authenticated && match action {\n" ++
  String.join (actions.map fun a => "        Action::" ++ a.name ++ " => " ++
    String.intercalate " && " ((required a).map fun g => "facts." ++ g.name) ++ ",\n") ++
  "    }\n}\n\n" ++
  "#[rustfmt::skip]\npub fn granted(actor: bool, scope: bool, capability: bool, revoked: bool) -> bool {\n    match (actor, scope, capability, revoked) {\n" ++
  String.join ([false,true].flatMap fun a => [false,true].flatMap fun s => [false,true].flatMap fun c => [false,true].map fun r =>
    s!"        ({a}, {s}, {c}, {r}) => {granted a s c r},\n") ++ "    }\n}\n\n" ++
  "#[rustfmt::skip]\npub fn review_eligible(subject: bool, independent: bool, complete: bool, available: bool, disposed: bool, blockers: bool) -> bool {\n    match (subject, independent, complete, available, disposed, blockers) {\n" ++
  String.join ([false,true].flatMap fun s => [false,true].flatMap fun i => [false,true].flatMap fun c => [false,true].flatMap fun a => [false,true].flatMap fun d => [false,true].map fun b =>
    s!"        ({s}, {i}, {c}, {a}, {d}, {b}) => {reviewEligible s i c a d b},\n") ++ "    }\n}\n\n" ++
  "pub fn review_ready(required: usize, eligible: usize, blockers: bool) -> bool {\n    required <= 2 && eligible >= required && !blockers\n}\n\n" ++ rustCommands

end AcWorkspace
