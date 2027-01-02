/-! Request replay and guarded reading edits. Emitted from
`Workspace.lean`; the store replays identical bytes itself, names the fields that differ
otherwise, and this rule decides. -/
namespace AcWorkspace

/-- A key whose stored bytes differ from the new request replays only what the caller read again.
The request-level fields, such as the actor the credential proved, must be unchanged. A question
may re-read its basis and the stale question it chose to replace after an answer or a new message.
A stand-in `open_work` may re-read only its basis: its caller-provided attempt key and wake claim
already fix the decision, while a new comment can advance the conversation basis between the
committed request and a retry whose response was lost. The text, mission, requirements,
consumer, source, wake key and conversation are the decision itself. -/
def replays (reread_basis reread_supersedes : Bool) (request command : List String) : Bool :=
  request.isEmpty && !command.isEmpty && command.all fun field =>
    (reread_basis && field == "basis") || (reread_supersedes && field == "supersedes")

theorem a_key_replays_exactly_what_the_caller_read_again
    (reread_basis reread_supersedes : Bool) (request command : List String) :
    replays reread_basis reread_supersedes request command = true ↔
      request = [] ∧ command ≠ [] ∧ ∀ field ∈ command,
        (reread_basis = true ∧ field = "basis") ∨ (reread_supersedes = true ∧ field = "supersedes") := by
  simp [replays, and_assoc]

theorem a_changed_decision_never_replays
    (reread_basis reread_supersedes : Bool) (request command : List String)
    (field : String) (changed : field ∈ command)
    (decided : (reread_basis = false ∨ field ≠ "basis") ∧ (reread_supersedes = false ∨ field ≠ "supersedes")) :
    replays reread_basis reread_supersedes request command = false := by
  grind [AcWorkspace.replays]

/-- A partial removal does not advance the report. Only removal of this subject
    invalidates a single-subject edit. Other subjects come from the writer's transaction. -/
def editReading (sameReporter : Bool) (seen current : Option Nat) (listed present : Bool) : Bool :=
  sameReporter && (seen == current) && (listed == present)

theorem edit_after_retractions (reporter : Bool) (seen current : Option Nat)
    (subject : String) (rows removed : List String) :
    editReading reporter seen current (rows.contains subject)
      ((rows.filter fun s => !removed.contains s).contains subject) = true ↔
    reporter = true ∧ seen = current ∧ (subject ∈ rows → subject ∉ removed) := by grind [AcWorkspace.editReading]

/-- Replies and resolutions belong to the holder at the time of the response. -/
def responder (followsMain bound assigned : Bool) : Bool := if followsMain then bound else assigned
theorem responder_exactly (followsMain bound assigned : Bool) :
    responder followsMain bound assigned = true ↔ (followsMain = true ∧ bound = true) ∨ (followsMain = false ∧ assigned = true) := by grind [AcWorkspace.responder]

/-- How a message stands against what has been adopted and interpreted so far. -/
inductive Mark where
  | uncovered | recent | covered
  deriving Repr, DecidableEq

/-- `adopted` and `interpreted` count the messages the adopted knowledge and the latest
interpretation read; `index` is the message's place in its conversation from zero. -/
def mark (adopted interpreted : Option Nat) (index : Nat) : Mark :=
  if adopted.any (· ≤ index) then .uncovered
  else if interpreted.any (· ≤ index) then .recent
  else .covered

theorem a_message_is_uncovered_exactly_from_the_count_adoption_read (adopted interpreted : Option Nat)
    (index : Nat) :
    mark adopted interpreted index = .uncovered ↔ ∃ count, adopted = some count ∧ count ≤ index := by
  cases adopted <;> cases interpreted <;> simp [mark] <;> (repeat' split) <;> simp_all <;> omega

theorem a_message_is_recent_exactly_within_adoption_and_from_the_count_interpreted
    (adopted interpreted : Option Nat) (index : Nat) :
    mark adopted interpreted index = .recent ↔
      (∀ count, adopted = some count → index < count) ∧
        ∃ count, interpreted = some count ∧ count ≤ index := by
  cases adopted <;> cases interpreted <;> simp [mark] <;> (repeat' split) <;> simp_all <;> omega

/-- Whether a comment may name a report: only when it names one, that report exists, and it
belongs to the same work the comment's conversation is about. An unbound comment is allowed. -/
def reportBound (hasReport found sameWork : Bool) : Bool :=
  !hasReport || (found && sameWork)

theorem an_unbound_comment_is_always_allowed (found sameWork : Bool) :
    reportBound false found sameWork = true := by simp [reportBound]

theorem a_named_report_binds_exactly_with_an_existing_same_work_report
    (found sameWork : Bool) :
    reportBound true found sameWork = (found && sameWork) := by simp [reportBound]

end AcWorkspace
