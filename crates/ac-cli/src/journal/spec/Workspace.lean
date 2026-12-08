import Lean
namespace AcWorkspace

inductive Action where
  | register | grant | revoke | open | discuss | context | comment | assign | take
  | report | wait | assess | revise | cancel | acknowledge | propose | review | dispose | publish
  | commission | revokeCommission | bind | frame | question | answer | interpret | work | reconcile | attestSource | hold | observe
  deriving Repr, DecidableEq, BEq

inductive Guard where
  | authenticated | commander | session | participant | create | work | manage | assess
  | publish | routed | basis | covered | previous | proposal | reviewed
  | lifecycle | enrolled | respondent
  deriving Repr, DecidableEq, BEq

inductive Capability where
  | create | work | manage | assess | publish
  deriving Repr, DecidableEq, BEq

def actions : List Action := [.register, .grant, .revoke, .open, .discuss, .context, .comment,
  .assign, .take, .report, .wait, .assess, .revise, .cancel, .acknowledge, .propose, .review, .dispose, .publish,
  .commission, .revokeCommission, .bind, .frame, .question, .answer, .interpret, .work, .reconcile, .attestSource, .hold, .observe]
def guards : List Guard := [.authenticated, .commander, .session, .participant, .create, .work,
  .manage, .assess, .publish, .routed, .basis, .covered, .previous, .proposal, .reviewed,
  .lifecycle, .enrolled, .respondent]
def capabilities : List Capability := [.create, .work, .manage, .assess, .publish]

def required : Action → List Guard
  | .register | .grant | .revoke | .commission | .revokeCommission | .attestSource => [.commander]
  | .bind => [.lifecycle, .enrolled]
  | .frame | .question => [.manage, .basis, .covered, .previous]
  | .answer => [.participant, .respondent, .proposal, .basis, .covered, .previous]
  | .interpret | .work => [.create, .basis, .covered, .previous]
  | .reconcile => [.manage, .proposal]
  | .open | .discuss => [.create]
  | .context | .assign | .revise | .cancel | .hold => [.manage]
  | .comment | .acknowledge => [.participant]
  | .observe => [.session]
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

def commissioned (actor scope capability revoked generation enrolled : Bool) : Bool :=
  granted actor scope capability revoked && generation && enrolled

theorem replaced_binding_denied (actor scope capability revoked enrolled : Bool) :
    commissioned actor scope capability revoked false enrolled = false := by simp [commissioned]

theorem revoked_commission_denied (actor scope capability generation enrolled : Bool) :
    commissioned actor scope capability true generation enrolled = false := by simp [commissioned, granted]

theorem enrolled_successor_witness :
    allowed .bind (fun g => g != .commander) = true := by decide

theorem delegated_interpretation_witness :
    allowed .interpret (fun g => g != .commander) = true := by decide

theorem wrong_respondent_denied (facts : Guard → Bool) (h : facts .respondent = false) :
    allowed .answer facts = false := by simp [allowed, required, h]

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
  | .commission => "Commission" | .revokeCommission => "RevokeCommission" | .bind => "Bind"
  | .frame => "Frame" | .question => "Question" | .answer => "Answer" | .interpret => "Interpret"
  | .work => "Work" | .reconcile => "Reconcile" | .attestSource => "AttestSource" | .hold => "Hold" | .observe => "Observe"

def Guard.name : Guard → String
  | .authenticated => "authenticated" | .commander => "commander" | .session => "session"
  | .participant => "participant" | .create => "create" | .work => "work" | .manage => "manage"
  | .assess => "assess" | .publish => "publish" | .routed => "routed" | .basis => "basis"
  | .covered => "covered" | .previous => "previous" | .proposal => "proposal" | .reviewed => "reviewed"
  | .lifecycle => "lifecycle" | .enrolled => "enrolled" | .respondent => "respondent"

/-- A reading stands for the present only while its source keeps reporting: past its validity it
is shown as unknown, whatever level it last carried. -/
def fresh (age valid : Nat) : Bool := age ≤ valid

theorem a_reading_past_its_validity_is_not_fresh (age valid : Nat) (late : valid < age) :
    fresh age valid = false := by simp [fresh]; omega

theorem a_stale_reading_stays_stale_without_a_new_report (age later valid : Nat)
    (stale : fresh age valid = false) (after : age ≤ later) : fresh later valid = false := by
  simp [fresh] at *; omega

def Capability.name : Capability → String
  | .create => "Create" | .work => "Work" | .manage => "Manage" | .assess => "Assess" | .publish => "Publish"

def Guard.capability : Guard → Option Capability
  | .create => some .create | .work => some .work | .manage => some .manage
  | .assess => some .assess | .publish => some .publish | _ => none

/-- The delegated capability an action's decision rests on, if its rule names one. -/
def Action.capability (a : Action) : Option Capability := (required a).findSome? Guard.capability

theorem an_action_without_a_capability_guard_rests_on_none :
    Action.capability .comment = none ∧ Action.capability .register = none := by decide

def Action.operation (a : Action) : String :=
  String.ofList (a.name.toList.foldl (fun out c =>
    out ++ (if c.isUpper && !out.isEmpty then ['_', c.toLower] else [c.toLower])) [])

def Action.fields : Action → List (String × String)
  | .register => [("session", "String"), ("engine", "String"), ("provider_session", "String"), ("label", "String")]
  | .grant => [("session", "String"), ("scope", "super::types::Scope"), ("capabilities", "Vec<Capability>"), ("source", "crate::journal::Source"), ("reason", "String")]
  | .revoke => [("grant", "String"), ("reason", "String")]
  | .open => [("title", "String"), ("body", "String"), ("requirements", "String"), ("session", "Option<String>"), ("consumer", "String")]
  | .discuss => [("target", "super::types::Target"), ("body", "String"), ("session", "Option<String>"), ("images", "Option<Vec<String>>")]
  | .context => [("thread", "String"), ("revision", "u64"), ("target", "super::types::Target"), ("reason", "String")]
  | .comment => [("thread", "String"), ("body", "String"), ("images", "Option<Vec<String>>")]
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
  | .commission => [("role", "String"), ("sessions", "Vec<String>"), ("scope", "super::types::Scope"), ("capabilities", "Vec<Capability>"), ("source", "crate::journal::Source"), ("reason", "String")]
  | .revokeCommission => [("commission", "String"), ("reason", "String")]
  | .bind => [("commission", "String"), ("generation", "u64"), ("session", "String"), ("reason", "String"), ("evidence", "Vec<crate::journal::Evidence>")]
  | .frame => [("thread", "String"), ("basis", "super::wiki::Basis"), ("title", "String"), ("summary", "String"), ("next", "String"), ("attention", "super::types::Attention"), ("links", "Vec<super::types::Target>"), ("evidence", "Vec<crate::journal::Evidence>")]
  | .question => [("thread", "String"), ("basis", "super::wiki::Basis"), ("body", "String"), ("options", "Vec<String>"), ("respondent", "String"), ("affects", "Vec<super::types::Target>"), ("supersedes", "Option<String>")]
  | .answer => [("thread", "String"), ("question", "String"), ("basis", "super::wiki::Basis"), ("body", "String")]
  | .interpret => [("thread", "String"), ("basis", "super::wiki::Basis"), ("mission", "Option<String>"), ("mission_revision", "Option<u64>"), ("title", "String"), ("intent", "String"), ("source", "crate::journal::Source"), ("reason", "String")]
  | .work => [("thread", "String"), ("basis", "super::wiki::Basis"), ("mission", "String"), ("mission_revision", "u64"), ("title", "String"), ("requirements", "String"), ("consumer", "String"), ("session", "Option<String>")]
  | .reconcile => [("thread", "String"), ("publication", "String"), ("reason", "String")]
  | .attestSource => [("source", "crate::journal::Source"), ("content_digest", "String"), ("evidence", "Vec<crate::journal::Evidence>")]
  | .hold => [("thread", "String"), ("seconds", "u64"), ("reason", "String")]
  | .observe => [("valid_seconds", "u64"), ("unknown_seconds", "Option<u64>"), ("settle_seconds", "Option<u64>"), ("readings", "Vec<super::types::Reading>")]

def commandDescriptions : Lean.Json := Lean.Json.arr (actions.map fun a => Lean.Json.mkObj [
  ("operation", Lean.toJson a.operation),
  ("fields", Lean.Json.mkObj (a.fields.map fun (name, type) => (name, Lean.toJson type))),
  ("required_facts", Lean.toJson ("authenticated" :: (required a).map Guard.name))]).toArray

def rustCommands : String :=
  "#[derive(Debug, serde::Deserialize, serde::Serialize)]\n" ++
  "#[serde(tag = \"operation\", rename_all = \"snake_case\", deny_unknown_fields)]\n" ++
  "pub enum Command {\n" ++ String.join (actions.map fun a =>
    "    " ++ a.name ++ " {\n" ++ String.join (a.fields.map fun (name, type) =>
      (if name == "images" || name == "unknown_seconds" || name == "settle_seconds" then "        #[serde(default, skip_serializing_if = \"Option::is_none\")]\n" else "") ++
      "        " ++ name ++ ": " ++ type ++ ",\n") ++ "    },\n") ++ "}\n\n" ++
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
  String.join (actions.map fun a => "| " ++ a.operation ++ " | " ++ String.intercalate ", " ((required a).map Guard.name) ++ " |\n") ++
  "\nOnly the commander changes grants and commissions. Binding requires the active expected generation and an enrolled successor; original commissions remain the authority. Registered participants can contribute without adopting decisions. Frames and interpretations require a current complete basis; answers also require the named respondent and unanswered question. Capability, scope and revocation are distinct from identity and routing. Existing journal consumer, revision, generation and owner checks still apply. Publication repeats coverage, original authority and review checks during recovery, including successor reconciliation. External review provenance is recorded, not cryptographically attested. A registered identity reports readings only under its own name; a reading grants no authority and starts no delivery, and past the validity its source declared it is shown as unknown.\n"

def rustSource : String :=
  "// Generated from journal/spec/Workspace.lean.\n" ++
  "pub const RULES: &str = " ++ (Lean.Json.str readable).compress ++ ";\n\n" ++
  "pub const COMMAND_DESCRIPTIONS: &str = " ++ (Lean.Json.str commandDescriptions.compress).compress ++ ";\n\n" ++
  "#[derive(Clone, Copy)]\npub enum Action {\n" ++
  String.join (actions.map fun a => "    " ++ a.name ++ ",\n") ++ "}\n\n" ++
  "#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]\n#[serde(rename_all = \"snake_case\")]\npub enum Capability {\n" ++
  String.join (capabilities.map fun c => "    " ++ c.name ++ ",\n") ++ "}\n\n" ++
  "#[derive(Default)]\npub struct Facts {\n" ++
  String.join (guards.map fun g => "    pub " ++ g.name ++ ": bool,\n") ++ "}\n\n" ++
  "impl Action {\n    /// The delegated capability this action's decision rests on, if its rule names one.\n    #[rustfmt::skip]\n    pub fn capability(self) -> Option<Capability> {\n        match self {\n" ++
  String.join (actions.map fun a => "            Self::" ++ a.name ++ " => " ++
    (match a.capability with | some c => "Some(Capability::" ++ c.name ++ ")" | none => "None") ++ ",\n") ++
  "        }\n    }\n}\n\n" ++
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
  "#[rustfmt::skip]\npub fn commissioned(actor: bool, scope: bool, capability: bool, revoked: bool, generation: bool, enrolled: bool) -> bool {\n    match (actor, scope, capability, revoked, generation, enrolled) {\n" ++
  String.join ([false,true].flatMap fun a => [false,true].flatMap fun s => [false,true].flatMap fun c => [false,true].flatMap fun r => [false,true].flatMap fun g => [false,true].map fun e =>
    s!"        ({a}, {s}, {c}, {r}, {g}, {e}) => {commissioned a s c r g e},\n") ++ "    }\n}\n\n" ++
  "/// Whether a reading still stands for the present: its source reported within the validity it declared.\npub fn fresh(age_seconds: u64, valid_seconds: u64) -> bool {\n    age_seconds <= valid_seconds\n}\n\n" ++
  "pub fn review_ready(required: usize, eligible: usize, blockers: bool) -> bool {\n    required <= 2 && eligible >= required && !blockers\n}\n\n" ++ rustCommands

end AcWorkspace
