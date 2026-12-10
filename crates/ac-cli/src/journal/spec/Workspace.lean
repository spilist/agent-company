import Lean
import Translate
namespace AcWorkspace
inductive Action where
  | register | grant | revoke | open | discuss | context | comment | assign | returnThread | take
  | report | wait | assess | revise | cancel | acknowledge | propose | review | dispose | publish
  | commission | revokeCommission | bind | frame | question | answer | interpret | work | reconcile | attestSource | hold | observe | amend | repository | promise | resolvePromise | rebindPromise | messageOutcome | resolveReply | wip | partition
  deriving Repr, DecidableEq
inductive Guard where
  | authenticated | commander | administrator | session | participant | create | work | manage | assess
  | publish | routed | basis | covered | previous | proposal | reviewed
  | lifecycle | enrolled | respondent | author
  deriving Repr, DecidableEq

inductive Capability where
  | create | work | manage | assess | publish
  deriving Repr, DecidableEq

def actions : List Action := [.register, .grant, .revoke, .open, .discuss, .context, .comment,
  .assign, .returnThread, .take, .report, .wait, .assess, .revise, .cancel, .acknowledge, .propose, .review, .dispose, .publish,
  .commission, .revokeCommission, .bind, .frame, .question, .answer, .interpret, .work, .reconcile, .attestSource, .hold, .observe, .amend, .repository, .promise, .resolvePromise, .rebindPromise, .messageOutcome, .resolveReply, .wip, .partition]
def guards : List Guard := [.authenticated, .commander, .administrator, .session, .participant, .create, .work,
  .manage, .assess, .publish, .routed, .basis, .covered, .previous, .proposal, .reviewed,
  .lifecycle, .enrolled, .respondent, .author]
def required : Action → List Guard
  | .register | .grant | .revoke => [.administrator]
  | .commission | .revokeCommission | .attestSource | .wip => [.commander]
  | .bind => [.lifecycle, .enrolled]
  | .frame | .question => [.manage, .basis, .covered, .previous]
  | .answer => [.participant, .respondent, .proposal, .basis, .covered, .previous]
  | .interpret | .work => [.create, .basis, .covered, .previous]
  | .reconcile => [.manage, .proposal]
  | .open | .discuss => [.create]
  | .context | .assign | .returnThread | .revise | .cancel | .hold | .repository => [.manage]
  | .comment | .acknowledge => [.participant]
  | .promise | .messageOutcome | .resolveReply | .partition => [.participant, .session]
  | .resolvePromise | .rebindPromise => [.participant, .session, .author]
  | .observe => [.session]
  | .amend => [.participant, .author]
  | .review => [.participant, .proposal]
  | .dispose => [.publish, .proposal]
  | .assess => [.assess]
  | .propose => [.participant, .basis, .covered, .previous]
  | .publish => [.publish, .basis, .covered, .proposal, .previous, .reviewed]
  | .take | .report | .wait => [.session, .work, .routed]

def allowed (action : Action) (facts : Guard → Bool) : Bool :=
  facts .authenticated && (required action).all facts

/-- Names no session may register under: the person, the server's own posts and the key file. -/
def reserved (name : String) : Bool :=
  name == "commander" || name == "controller" || name == "administration"

/-- Whether an actor counts as a session: it is registered, and not under a reserved name, which an
older store may hold as a registered session. -/
def sessionActor (name : String) (registered : Bool) : Bool :=
  !reserved name && registered

theorem a_reserved_name_is_never_a_session (name : String) (registered : Bool)
    (h : reserved name = true) : sessionActor name registered = false := by simp [sessionActor, h]

/-- Whether a request's `acting` stands. A request by the administration key names the session on
whose behalf it is made and carries that session's own credential; no other request names one. -/
def actingStands (administration named proved : Bool) : Bool :=
  (administration && named && proved) || (!administration && !named)

theorem an_administration_request_stands_exactly_with_a_named_and_proved_acting_session
    (named proved : Bool) : actingStands true named proved = true ↔ named = true ∧ proved = true := by
  simp [actingStands]

theorem only_an_administration_request_names_an_acting_session (named proved : Bool) :
    actingStands false named proved = true ↔ named = false := by simp [actingStands]

/-- What the administration key presents: an identified administrator that is never the commander,
a session, a participant, a holder of any capability or a party to a commission, whatever evidence
the request carries. -/
def administration (evidence : Guard → Bool) (guard : Guard) : Bool :=
  match guard with
  | .authenticated | .administrator => true
  | .commander | .session | .participant | .create | .work | .manage | .assess | .publish
  | .lifecycle => false
  | other => evidence other

theorem administration_passes_exactly_register_grant_and_revoke (action : Action)
    (evidence : Guard → Bool) :
    allowed action (administration evidence) = true ↔
      action = .register ∨ action = .grant ∨ action = .revoke := by
  cases action <;> simp [allowed, required, administration]

/-- A recorded ended worker grant can recover its task route only if no later assignment
supersedes the end. The identity and scoped grant are facts read from the store. -/
def recoverWorkerRoute (worker scopeMatches ended laterAssignment : Bool) : Bool :=
  worker && scopeMatches && ended && !laterAssignment

theorem recovery_never_overrides_a_later_assignment (worker scopeMatches ended : Bool) :
    recoverWorkerRoute worker scopeMatches ended true = false := by simp [recoverWorkerRoute]

/-- A return is valid only for the session and route generation the caller observed. -/
def returnRoute (sameSession sameGeneration : Bool) : Bool := sameSession && sameGeneration

theorem return_never_overrides_a_changed_route (sameSession : Bool) :
    returnRoute sameSession false = false := by simp [returnRoute]

/-- An assignment observed at or below the current generation commits on the current one, so a return in between does not reject it. -/
def assignWins (observed current : Nat) : Bool := decide (observed ≤ current)
theorem an_assignment_observed_before_a_return_still_wins (observed before : Nat) (h : observed ≤ before) : assignWins observed (before + 1) = true := by simp [assignWins]; omega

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

/-- A sent message is corrected only by the identity that wrote it, so the commander's words are
changed by the commander alone. -/
theorem only_its_author_amends_a_message (facts : Guard → Bool) (other : facts .author = false) :
    allowed .amend facts = false := by simp [allowed, required, other]

theorem an_author_amends_without_any_delegated_capability :
    allowed .amend (fun g => g == .authenticated || g == .participant || g == .author) = true := by decide

def reviewEligible (subject independent complete available disposed blockers : Bool) : Bool :=
  subject && independent && complete && available && disposed && !blockers

def reviewReady (needed eligible : Nat) (blockers : Bool) : Bool :=
  needed ≤ 2 && eligible ≥ needed && !blockers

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

theorem grant_changes_require_administrator (facts : Guard → Bool)
    (h : allowed .grant facts = true ∨ allowed .revoke facts = true) : facts .administrator = true := by
  cases h with
  | inl h => exact successful_checks_required .grant facts h .administrator (by simp [required])
  | inr h => exact successful_checks_required .revoke facts h .administrator (by simp [required])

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
  | .wip => "Wip" | .register => "Register" | .grant => "Grant" | .revoke => "Revoke" | .open => "Open"
  | .discuss => "Discuss" | .context => "Context" | .comment => "Comment" | .assign => "Assign"
  | .returnThread => "ReturnThread" | .take => "Take" | .report => "Report" | .wait => "Wait" | .assess => "Assess"
  | .revise => "Revise" | .cancel => "Cancel" | .acknowledge => "Acknowledge"
  | .propose => "Propose" | .review => "Review" | .dispose => "Dispose" | .publish => "Publish"
  | .commission => "Commission" | .revokeCommission => "RevokeCommission" | .bind => "Bind"
  | .frame => "Frame" | .question => "Question" | .answer => "Answer" | .interpret => "Interpret"
  | .work => "Work" | .reconcile => "Reconcile" | .attestSource => "AttestSource" | .hold => "Hold" | .repository => "Repository" | .observe => "Observe"
  | .partition => "Partition" | .amend => "Amend" | .promise => "Promise" | .resolvePromise => "ResolvePromise" | .rebindPromise => "RebindPromise" | .messageOutcome => "MessageOutcome" | .resolveReply => "ResolveReply"

def Guard.name : Guard → String
  | .authenticated => "authenticated" | .commander => "commander" | .administrator => "administrator" | .session => "session"
  | .participant => "participant" | .create => "create" | .work => "work" | .manage => "manage"
  | .assess => "assess" | .publish => "publish" | .routed => "routed" | .basis => "basis"
  | .covered => "covered" | .previous => "previous" | .proposal => "proposal" | .reviewed => "reviewed"
  | .lifecycle => "lifecycle" | .enrolled => "enrolled" | .respondent => "respondent"
  | .author => "author"

/-- A reply is owed until the assigned session responds or records a reasoned resolution. -/
def replyOwed (human : Bool) (messageOrder replyOrder resolutionOrder : Nat) : Bool :=
  human && replyOrder < messageOrder && resolutionOrder < messageOrder

theorem reply_owed_without_response : replyOwed true 1 0 0 = true := by decide

theorem a_later_reply_clears_debt (messageOrder : Nat) :
    replyOwed true messageOrder messageOrder 0 = false := by simp [replyOwed]

/-- A promise refers to an actual human message in the same conversation. Its author is an agent. -/
def promiseAllowed (sourceIsCommander sameThread isSession : Bool) : Bool :=
  sourceIsCommander && sameThread && isSession

/-- An outcome uses an existing response, task or reasoned refusal. -/
def outcomeKind (kind : String) : Bool :=
  kind == "answered" || kind == "work" || kind == "declined"

inductive PromiseStatus where
  | open_ | fulfilled | withdrawn
  deriving Repr, DecidableEq

def promiseStatus (resolved evidence : Bool) : PromiseStatus :=
  if !resolved then .open_ else if evidence then .fulfilled else .withdrawn

def promiseOverdue (isOpen : Bool) (deadline now : Nat) : Bool :=
  isOpen && deadline < now

def evidenceReference (found hash : Bool) : Bool := found || hash

def outcomeReason (declined hasReason : Bool) : Bool :=
  !declined || hasReason

def replyKind (kind : String) : Bool :=
  kind == "answered" || kind == "declined"

/-- One open promise can end once, either with evidence or with a reason, never both. -/
def promiseResolution (isOpen owner evidence reason : Bool) : Bool :=
  isOpen && owner && ((evidence && !reason) || (!evidence && reason))

theorem promise_cannot_resolve_twice (owner evidence reason : Bool) :
    promiseResolution false owner evidence reason = false := by simp [promiseResolution]

theorem promise_requires_one_outcome (isOpen owner : Bool) :
    promiseResolution isOpen owner false false = false ∧ promiseResolution isOpen owner true true = false := by
  simp [promiseResolution]

/-- An observable outcome names one existing record: a task, a comment, or a commit. -/
def promiseOutcomeKind (kind : String) : Bool :=
  kind == "task" || kind == "comment" || kind == "commit"

/-- A bound outcome can be judged when its kind is known, its record exists, and
its phase (for a task) names a phase. An unbound promise is always checkable:
a human judges its evidence at resolution. The phase name itself is read from
the store in Rust; the rule takes its validity as a fact. -/
def promiseOutcomeCheckable (bound kindValid refFound phaseValid : Bool) : Bool :=
  !bound || (kindValid && refFound && phaseValid)

/-- A checkable outcome holds when its record matches what the promise bound:
the task has reached the phase, the comment exists, or the commit is well-formed
and is the bound reference. -/
def promiseOutcomeHolds (checkable matched : Bool) : Bool :=
  checkable && matched

/-- An overdue promise alerts exactly once: while it is open and overdue,
before its notification is recorded. -/
def promiseOverdueAlert (isOpen overdue alreadyNotified : Bool) : Bool :=
  isOpen && overdue && !alreadyNotified

/-- An open promise can be rebound once by its owner, while it is still open. -/
def promiseRebind (isOpen owner : Bool) : Bool :=
  isOpen && owner

/-- A bound promise is resolved only with evidence naming its bound outcome. -/
def evidenceMatchesBound (bound : Bool) (outcomeRef evidence : String) : Bool :=
  !bound || outcomeRef == evidence

theorem outcome_holds_requires_checkable (matched : Bool) :
    promiseOutcomeHolds false matched = false := by simp [promiseOutcomeHolds]

theorem overdue_alerts_once (isOpen overdue : Bool) :
    promiseOverdueAlert isOpen overdue true = false := by simp [promiseOverdueAlert]

theorem promise_cannot_rebind_closed (owner : Bool) :
    promiseRebind false owner = false := by simp [promiseRebind]

theorem unbound_evidence_is_unchecked (outcomeRef evidence : String) :
    evidenceMatchesBound false outcomeRef evidence = true := by simp [evidenceMatchesBound]

/-- A reading stands for the present only while its source keeps reporting: past its validity it
is shown as unknown, whatever level it last carried. -/
def fresh (age valid : Nat) : Bool := age ≤ valid

theorem a_reading_past_its_validity_is_not_fresh (age valid : Nat) (late : valid < age) :
    fresh age valid = false := by simp [fresh]; omega

theorem a_stale_reading_stays_stale_without_a_new_report (age later valid : Nat)
    (stale : fresh age valid = false) (after : age ≤ later) : fresh later valid = false := by
  simp [fresh] at *; omega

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
  | .open => [("title", "String"), ("body", "String"), ("requirements", "String"), ("session", "Option<String>"), ("consumer", "String"), ("repository", "Option<String>")]
  | .discuss => [("target", "super::types::Target"), ("body", "String"), ("session", "Option<String>"), ("images", "Option<Vec<String>>")]
  | .context => [("thread", "String"), ("revision", "u64"), ("target", "super::types::Target"), ("reason", "String")]
  | .comment => [("thread", "String"), ("body", "String"), ("images", "Option<Vec<String>>"), ("in_reply_to", "Option<String>"), ("outcome", "Option<String>"), ("reason", "Option<String>")]
  | .promise => [("thread", "String"), ("body", "String"), ("source", "String"), ("deadline", "String"), ("outcome_kind", "Option<String>"), ("outcome_reference", "Option<String>"), ("outcome_phase", "Option<String>")]
  | .resolvePromise => [("thread", "String"), ("promise", "String"), ("evidence", "Option<String>"), ("reason", "Option<String>")]
  | .rebindPromise => [("thread", "String"), ("promise", "String"), ("outcome_kind", "Option<String>"), ("outcome_reference", "Option<String>"), ("outcome_phase", "Option<String>")]
  | .messageOutcome => [("thread", "String"), ("source", "String"), ("kind", "String"), ("reference", "String"), ("reason", "Option<String>")]
  | .partition => [("thread", "String"), ("source", "String"), ("digest", "String"), ("previous", "Option<String>"), ("spans", "Vec<super::partition::Span>")]
  | .resolveReply => [("thread", "String"), ("source", "String"), ("digest", "String"), ("reason", "String")]
  | .assign => [("thread", "String"), ("generation", "u64"), ("expected", "Option<crate::journal::Expected>"), ("session", "Option<String>"), ("reason", "String"), ("resume_report", "Option<String>"), ("resume_trigger", "Option<String>")]
  | .returnThread => [("thread", "String"), ("generation", "u64"), ("session", "String")]
  | .take => [("task", "String"), ("expected", "crate::journal::Expected")]
  | .report => [("task", "String"), ("expected", "crate::journal::Expected"), ("sortie", "String"), ("summary", "String"), ("evidence", "Vec<crate::journal::Evidence>"), ("commit", "Option<String>")]
  | .wait => [("task", "String"), ("expected", "crate::journal::Expected"), ("sortie", "String"), ("reason", "String"), ("resume_when", "String"), ("uncertain", "bool"), ("commit", "Option<String>")]
  | .assess => [("task", "String"), ("expected", "crate::journal::Expected"), ("report", "String"), ("verdict", "crate::journal::Verdict"), ("summary", "String"), ("evidence", "Vec<crate::journal::Evidence>")]
  | .revise => [("task", "String"), ("expected", "crate::journal::Expected"), ("title", "String"), ("requirements", "String"), ("consumer", "String"), ("reason", "String")]
  | .cancel => [("task", "String"), ("expected", "crate::journal::Expected"), ("reason", "String")]
  | .acknowledge => [("thread", "String"), ("comment", "String"), ("digest", "String")]
  | .propose => [("thread", "String"), ("basis", "super::wiki::Basis"), ("title", "String"), ("markdown", "String"), ("critique", "super::wiki::Critique")]
  | .review => [("thread", "String"), ("proposal", "String"), ("review", "super::wiki::Review")]
  | .dispose => [("thread", "String"), ("review", "String"), ("dispositions", "Vec<super::wiki::Disposition>")]
  | .publish => [("thread", "String"), ("proposal", "String"), ("digest", "String")]
  | .commission => [("role", "String"), ("sessions", "Vec<String>"), ("scope", "super::types::Scope"), ("capabilities", "Vec<Capability>"), ("source", "crate::journal::Source"), ("reason", "String")]
  | .revokeCommission => [("commission", "String"), ("reason", "String")]
  | .bind => [("commission", "String"), ("generation", "u64"), ("session", "String"), ("reason", "String"), ("evidence", "Vec<crate::journal::Evidence>")]
  | .frame => [("thread", "String"), ("basis", "super::wiki::Basis"), ("title", "String"), ("summary", "String"), ("next", "String"), ("attention", "super::types::Attention"), ("links", "Vec<super::types::Target>"), ("evidence", "Vec<crate::journal::Evidence>")]
  | .question => [("thread", "String"), ("basis", "super::wiki::Basis"), ("body", "String"), ("options", "Vec<String>"), ("respondent", "String"), ("affects", "Vec<super::types::Target>"), ("supersedes", "Option<String>")]
  | .answer => [("thread", "String"), ("question", "String"), ("basis", "super::wiki::Basis"), ("body", "String"), ("images", "Option<Vec<String>>")]
  | .interpret => [("thread", "String"), ("basis", "super::wiki::Basis"), ("mission", "Option<String>"), ("mission_revision", "Option<u64>"), ("title", "String"), ("intent", "String"), ("source", "crate::journal::Source"), ("reason", "String"), ("repository", "Option<String>")]
  | .work => [("thread", "String"), ("basis", "super::wiki::Basis"), ("mission", "String"), ("mission_revision", "u64"), ("title", "String"), ("requirements", "String"), ("consumer", "String"), ("session", "Option<String>"), ("repository", "Option<String>"), ("in_reply_to", "Option<String>")]
  | .reconcile => [("thread", "String"), ("publication", "String"), ("reason", "String")]
  | .attestSource => [("source", "crate::journal::Source"), ("content_digest", "String"), ("evidence", "Vec<crate::journal::Evidence>")]
  | .hold => [("thread", "String"), ("seconds", "u64"), ("reason", "String")]
  | .repository => [("slug", "String"), ("remote", "Option<String>"), ("reason", "String")]
  | .amend => [("thread", "String"), ("comment", "String"), ("body", "String")]
  | .observe => [("valid_seconds", "u64"), ("unknown_seconds", "Option<u64>"), ("settle_seconds", "Option<u64>"), ("readings", "Vec<super::types::Reading>")]
  | .wip => [("limit", "u64"), ("reason", "String")]

def commandDescriptions : Lean.Json := Lean.Json.arr (actions.map fun a => Lean.Json.mkObj [
  ("operation", Lean.toJson a.operation),
  ("fields", Lean.Json.mkObj (a.fields.map fun (name, type) => (name, Lean.toJson type))),
  ("required_facts", Lean.toJson ("authenticated" :: (required a).map Guard.name))]).toArray

def rustCommands : String :=
  "#[derive(Debug, serde::Deserialize, serde::Serialize)]\n" ++
  "#[serde(tag = \"operation\", rename_all = \"snake_case\", deny_unknown_fields)]\n" ++
  "pub enum Command {\n" ++ String.join (actions.map fun a =>
    "    " ++ a.name ++ " {\n" ++ String.join (a.fields.map fun (name, type) =>
      (if name == "images" || name == "unknown_seconds" || name == "settle_seconds" || name == "repository" || name == "remote" || name == "in_reply_to" || name == "outcome" || name == "outcome_kind" || name == "outcome_reference" || name == "outcome_phase" || (name == "reason" && (a == .comment || a == .messageOutcome)) then "        #[serde(default, skip_serializing_if = \"Option::is_none\")]\n" else "") ++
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
  "\nThe commander or the administration key registers sessions and changes grants, and that key passes nothing else; only the commander changes commissions. Binding requires the active expected generation and an enrolled successor; original commissions remain the authority. Registered participants can contribute without adopting decisions. A sent message is amended only by the identity that wrote it; the original stays recorded. Frames and interpretations require a current complete basis; answers also require the named respondent and unanswered question. Capability, scope and revocation are distinct from identity and routing. Existing journal consumer, revision, generation and owner checks still apply. Publication repeats coverage, original authority and review checks during recovery, including successor reconciliation. External review provenance is recorded, not cryptographically attested. A registered identity reports readings only under its own name; a reading grants no authority and starts no delivery, and past the validity its source declared it is shown as unknown.\n"

theorem an_action_is_allowed_exactly_for_an_identified_actor_with_every_required_fact
    (action : Action) (facts : Guard → Bool) :
    allowed action facts = true ↔
      facts .authenticated = true ∧ ∀ guard ∈ required action, facts guard = true := by
  simp [allowed]

theorem a_grant_holds_exactly_for_its_actor_scope_and_capability_while_unrevoked
    (actor scope capability revoked : Bool) :
    granted actor scope capability revoked = true ↔
      actor = true ∧ scope = true ∧ capability = true ∧ revoked = false := by
  simp [granted, and_assoc]

theorem a_commission_holds_exactly_for_a_grant_at_the_current_generation_of_an_enrolled_session
    (actor scope capability revoked generation enrolled : Bool) :
    commissioned actor scope capability revoked generation enrolled = true ↔
      granted actor scope capability revoked = true ∧ generation = true ∧ enrolled = true := by
  simp [commissioned, and_assoc]

theorem a_review_counts_exactly_when_every_fact_holds_and_nothing_blocks
    (subject independent complete available disposed blockers : Bool) :
    reviewEligible subject independent complete available disposed blockers = true ↔
      subject = true ∧ independent = true ∧ complete = true ∧ available = true ∧ disposed = true ∧
        blockers = false := by
  simp [reviewEligible, and_assoc]

theorem review_is_ready_exactly_with_at_most_two_required_all_eligible_and_no_blocker
    (required eligible : Nat) (blockers : Bool) :
    reviewReady required eligible blockers = true ↔
      required ≤ 2 ∧ required ≤ eligible ∧ blockers = false := by
  simp [reviewReady, and_assoc]

theorem a_reading_is_fresh_exactly_within_its_validity (age valid : Nat) :
    fresh age valid = true ↔ age ≤ valid := by simp [fresh]

/-- Where the proxy says a forwarded request began: on this machine, on another, or without one
readable address. -/
inductive Source where
  | unknown | here | elsewhere
  deriving Repr, DecidableEq

/-- How the identity route answers. -/
inductive Identity where
  | credential | nobody | foreign
  deriving Repr, DecidableEq

/-- The identity route gives the commander credential only to the workspace's own page, forwarded by
the proxy from another machine under exactly the configured login. The proxy names the machine
owner for every connection that starts on its own machine, whichever local account opened it. -/
def identity (proxied : Bool) (login : Option String) (sent : List String) (source : Source)
    (origin site : Bool) : Identity :=
  match login with
  | some name =>
    if !(proxied && sent == [name] && source == .elsewhere) then .nobody
    else if origin && site then .credential else .foreign
  | none => .nobody

theorem the_credential_is_given_exactly_to_the_own_page_forwarded_from_another_machine_under_the_login
    (proxied : Bool) (login : Option String) (sent : List String) (source : Source) (origin site : Bool) :
    identity proxied login sent source origin site = .credential ↔
      proxied = true ∧ (∃ name, login = some name ∧ sent = [name]) ∧ source = .elsewhere ∧
        origin = true ∧ site = true := by
  cases login <;> simp [identity] <;> split <;> grind

/-- A partition is fenced by the exact source, the preceding proposal and attachment scope. -/
def partitionBasis (sameSource samePrevious textOnly : Bool) : Bool :=
  sameSource && samePrevious && textOnly

def partitionSpan (cursor start finish total : Nat) : Bool :=
  cursor == start && start < finish && finish ≤ total

def partitionComplete (finish total : Nat) : Bool := finish == total

theorem stale_partition_is_denied (previous textOnly : Bool) :
    partitionBasis false previous textOnly = false := by simp [partitionBasis]

theorem a_partition_span_cannot_have_a_gap (cursor start finish total : Nat)
    (h : partitionSpan cursor start finish total = true) : cursor = start := by
  simp [partitionSpan] at h
  exact h.1.1

/-- Destinations are an explicit unknown or an extant target; refusals need a reason. -/
def partitionDestination (kind : String) (found emptyUnknown hasReason : Bool) : Bool :=
  if kind == "unknown" then emptyUnknown
  else (kind == "work" || kind == "answered" || kind == "promise" || kind == "declined") && found && (!(kind == "declined") || hasReason)

/-- A reconstructed historical source stands only when its entire saved coverage agrees. -/
def historicalSourceKnown (count last digest : Bool) : Bool := count && last && digest

theorem historical_source_wrong_digest_unknown (count last : Bool) :
    historicalSourceKnown count last false = false := by simp [historicalSourceKnown]

rust_module rules where
  emit_type Action
  emit_type Guard "#[allow(dead_code)]"
  emit_type Capability "#[derive(serde::Serialize, serde::Deserialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_facts Guard
  emit_fn required
  emit_fn Guard.capability
  emit_fn Action.capability
  emit_fn allowed
  emit_fn reserved
  emit_fn sessionActor
  emit_fn actingStands
  emit_fn recoverWorkerRoute
  emit_fn returnRoute
  emit_fn assignWins
  emit_fn granted
  emit_fn commissioned
  emit_fn reviewEligible
  emit_fn reviewReady
  emit_fn fresh
  emit_fn replyOwed
  emit_fn promiseAllowed
  emit_fn outcomeKind
  emit_fn outcomeReason
  emit_fn replyKind
  emit_fn evidenceReference
  emit_type PromiseStatus "#[derive(serde::Serialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_fn promiseStatus
  emit_fn promiseOverdue
  emit_fn promiseResolution
  emit_fn promiseOutcomeKind
  emit_fn promiseOutcomeCheckable
  emit_fn promiseOutcomeHolds
  emit_fn promiseOverdueAlert
  emit_fn promiseRebind
  emit_fn evidenceMatchesBound
  emit_fn partitionBasis
  emit_fn partitionSpan
  emit_fn partitionComplete
  emit_fn partitionDestination
  emit_fn historicalSourceKnown
  emit_type Source
  emit_type Identity
  emit_fn identity

def rustSource : String :=
  "// Generated from journal/spec/Workspace.lean.\n" ++
  "pub const RULES: &str = " ++ (Lean.Json.str readable).compress ++ ";\n\n" ++
  "pub const COMMAND_DESCRIPTIONS: &str = " ++ (Lean.Json.str commandDescriptions.compress).compress ++ ";\n\n" ++
  rules.rust ++ rustCommands

end AcWorkspace
