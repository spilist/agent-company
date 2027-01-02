import Lean
import Translate
namespace AcPromise

/-- A promise refers to an actual human message in the same conversation. Its author is an agent. -/
def promiseAllowed (sourceIsCommander sameThread isSession : Bool) : Bool :=
  sourceIsCommander && sameThread && isSession

/-- An outcome uses an existing response, task or reasoned refusal. -/
def outcomeKind (kind : String) : Bool :=
  kind == "answered" || kind == "work" || kind == "declined" || kind == "handed_over"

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
  kind == "answered" || kind == "declined" || kind == "handed_over"

theorem handed_over_is_a_reply_and_outcome :
    replyKind "handed_over" = true ∧ outcomeKind "handed_over" = true := by decide

/-- One open promise can end once, either with evidence or with a reason, never both. -/
def promiseResolution (isOpen owner evidence reason : Bool) : Bool :=
  isOpen && owner && ((evidence && !reason) || (!evidence && reason))

theorem promise_cannot_resolve_twice (owner evidence reason : Bool) :
    promiseResolution false owner evidence reason = false := by simp [promiseResolution]

theorem promise_requires_one_outcome (isOpen owner : Bool) :
    promiseResolution isOpen owner false false = false ∧ promiseResolution isOpen owner true true = false := by simp [promiseResolution]

/-- An observable outcome names one existing record: a task, a comment, or a commit. -/
def promiseOutcomeKind (kind : String) : Bool :=
  kind == "task" || kind == "comment" || kind == "commit"

/-- A bound outcome can be judged when its kind is known, its record exists, and
its phase (for a task) names a phase. An unbound promise is always checkable:
a human judges its evidence at resolution. The phase name itself is read from
the store in Rust; the rule takes its validity as a fact. For a commit, the
record counts as existing only when the promise's repository checkout knows the
commit and its git answers whether the commit is on the named main branch;
without that checkout or answer, the condition is wrong and stays unjudged. -/
def promiseOutcomeCheckable (bound kindValid refFound phaseValid : Bool) : Bool :=
  !bound || (kindValid && refFound && phaseValid)

/-- A checkable outcome holds when its record matches what the promise bound:
the task has reached the phase, the comment exists, or the commit has entered
the named main branch of the promise's repository checkout. -/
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

/-- When the bound outcome is observed exactly matching, ac closes that promise
itself and records the matching record as its evidence. A promise that is
unbound, unchecked or unmatched stays open. The facts are read from the store
in Rust; the rule decides only whether the close is due. -/
def promiseAutoClose (isOpen bound checkable holds : Bool) : Bool :=
  isOpen && bound && checkable && holds

theorem outcome_holds_requires_checkable (matched : Bool) :
    promiseOutcomeHolds false matched = false := by simp [promiseOutcomeHolds]

theorem overdue_alerts_once (isOpen overdue : Bool) :
    promiseOverdueAlert isOpen overdue true = false := by simp [promiseOverdueAlert]

theorem promise_cannot_rebind_closed (owner : Bool) :
    promiseRebind false owner = false := by simp [promiseRebind]

theorem unbound_evidence_is_unchecked (outcomeRef evidence : String) :
    evidenceMatchesBound false outcomeRef evidence = true := by simp [evidenceMatchesBound]

theorem auto_close_requires_holds (isOpen bound checkable : Bool) :
    promiseAutoClose isOpen bound checkable false = false := by simp [promiseAutoClose]

rust_module rules where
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
  emit_fn promiseAutoClose

def rustSource : String :=
  "// Generated from threads/spec/Promise.lean.\n" ++
  rules.rust

end AcPromise
