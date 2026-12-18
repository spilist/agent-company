/-! Request replay and guarded reading edits. Emitted from
`Workspace.lean`; the store replays identical bytes itself, names the fields that differ
otherwise, and this rule decides. -/
namespace AcWorkspace

/-- A key whose stored bytes differ from the new request replays only a question, when both are
questions, from the same request-level fields such as the actor the credential proved, and when
the only command fields that differ (`command`) are what the ask read: the basis and the stale
question it chose to replace, which a retry after an answer or a new message reads again. The
text, alternatives, respondent, evidence, subject and conversation are the decision itself. -/
def replays (question : Bool) (request command : List String) : Bool :=
  question && request.isEmpty && command.all fun field => field == "basis" || field == "supersedes"

theorem a_key_replays_exactly_a_question_that_only_read_again
    (question : Bool) (request command : List String) :
    replays question request command = true ↔
      question = true ∧ request = [] ∧ ∀ field ∈ command, field = "basis" ∨ field = "supersedes" := by
  simp [replays, and_assoc]

theorem a_changed_decision_never_replays (question : Bool) (request command : List String)
    (field : String) (changed : field ∈ command) (decided : field ≠ "basis" ∧ field ≠ "supersedes") :
    replays question request command = false := by
  cases h : replays question request command
  · rfl
  · have := (a_key_replays_exactly_a_question_that_only_read_again question request command).mp h
    rcases this with ⟨_, _, read⟩
    rcases read field changed with rfl | rfl <;> simp at decided

theorem another_actor_never_replays (question : Bool) (request command : List String)
    (field : String) (changed : field ∈ request) : replays question request command = false := by
  cases request <;> simp_all [replays]

theorem only_a_question_replays_changed_bytes (request command : List String) :
    replays false request command = false := by simp [replays]

theorem a_question_retry_after_the_world_moved_replays :
    replays true [] ["basis", "supersedes"] = true := by decide

/-- A partial removal does not advance the report. Only removal of this subject
    invalidates a single-subject edit. Other subjects come from the writer's transaction. -/
def editReading (sameReporter : Bool) (seen current : Option Nat) (listed present : Bool) : Bool :=
  sameReporter && (seen == current) && (listed == present)

theorem edit_after_retractions (reporter : Bool) (seen current : Option Nat)
    (subject : String) (rows removed : List String) :
    editReading reporter seen current (rows.contains subject)
      ((rows.filter fun s => !removed.contains s).contains subject) = true ↔
    reporter = true ∧ seen = current ∧ (subject ∈ rows → subject ∉ removed) := by
  by_cases h : subject ∈ rows <;> by_cases r : subject ∈ removed <;> simp [editReading, h, r]

end AcWorkspace
