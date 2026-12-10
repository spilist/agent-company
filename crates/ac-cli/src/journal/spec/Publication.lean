import Lean
import Translate

namespace AcPublication

inductive File where
  | missing | matching | different
  deriving Repr, DecidableEq

inductive Decision where
  | write | adopt | conflict | superseded
  deriving Repr, DecidableEq

def decide (current previous covered authorized reviewed : Bool) (file : File) : Decision :=
  if current && previous && covered && authorized && reviewed then
    match file with
    | .missing => .write
    | .matching => .adopt
    | .different => .conflict
  else .superseded

theorem adoption_requires_current_covered_authorized_reviewed_basis_and_exact_file
    (current previous covered authorized reviewed : Bool) (file : File)
    (h : decide current previous covered authorized reviewed file = .adopt) :
    current = true ∧ previous = true ∧ covered = true ∧ authorized = true ∧ reviewed = true ∧ file = .matching := by
  cases current <;> cases previous <;> cases covered <;> cases authorized <;> cases reviewed <;> cases file <;> simp_all [decide]

theorem a_conflicting_file_is_never_replaced (current previous covered authorized reviewed : Bool) :
    decide current previous covered authorized reviewed .different ≠ .write := by
  cases current <;> cases previous <;> cases covered <;> cases authorized <;> cases reviewed <;> simp [decide]

theorem stale_work_is_not_adopted (previous covered authorized reviewed : Bool) (file : File) :
    decide false previous covered authorized reviewed file = .superseded := by simp [decide]

theorem unknown_or_stale_coverage_is_not_adopted (current previous authorized reviewed : Bool) (file : File) :
    decide current previous false authorized reviewed file = .superseded := by simp [decide]

theorem revoked_authority_is_not_adopted (current previous covered reviewed : Bool) (file : File) :
    decide current previous covered false reviewed file = .superseded := by simp [decide]

theorem missing_required_review_is_not_adopted (current previous covered authorized : Bool) (file : File) :
    decide current previous covered authorized false file = .superseded := by simp [decide]

theorem a_lost_receipt_recovers_without_another_write :
    decide true true true true true .matching = .adopt := by rfl

/-- Whether a conclusion stands on a task that has been accepted or on work still being carried out.
Only the server derives it, from the task's phase when the conclusion is proposed. -/
inductive Standing where
  | settled | progress
  deriving Repr, DecidableEq

def standingOf (accepted : Bool) : Standing := if accepted then .settled else .progress

/-- The task facts a conclusion's basis needs: a settled one an accepted task and its delivered
report, one in progress a task that is neither accepted nor cancelled. -/
def taskHolds (standing : Standing) (accepted cancelled reported : Bool) : Bool :=
  match standing with
  | .settled => accepted && reported
  | .progress => !accepted && !cancelled

theorem a_settled_conclusion_needs_an_accepted_task_with_its_report (accepted cancelled reported : Bool)
    (h : taskHolds .settled accepted cancelled reported = true) : accepted = true ∧ reported = true := by
  cases accepted <;> cases reported <;> simp_all [taskHolds]

theorem a_conclusion_in_progress_never_holds_for_an_accepted_or_cancelled_task (reported : Bool) :
    taskHolds .progress true false reported = false ∧ taskHolds .progress false true reported = false := by
  simp [taskHolds]

theorem a_task_not_yet_accepted_gives_progress_and_an_accepted_one_settled :
    standingOf false = .progress ∧ standingOf true = .settled := by simp [standingOf]

theorem an_accepted_task_holds_for_the_standing_it_gives (cancelled reported : Bool) :
    taskHolds (standingOf true) true cancelled reported = reported := by simp [standingOf, taskHolds]

theorem an_open_task_holds_for_the_standing_it_gives (reported : Bool) :
    taskHolds (standingOf false) false false reported = true := by simp [standingOf, taskHolds]

def files : List File := [.missing, .matching, .different]
def File.name : File → String
  | .missing => "Missing" | .matching => "Matching" | .different => "Different"
def Decision.name : Decision → String
  | .write => "Write" | .adopt => "Adopt" | .conflict => "Conflict" | .superseded => "Superseded"
/-- How an adopted conclusion reads: verified only while it is current, and otherwise by the first
thing that stands against it: its file, then its basis, then coverage that was never recorded. -/
inductive Reading where
  | verified | unverified (file : Option File) | outdated | historical
  deriving Repr, DecidableEq

/-- `file` is `none` when the file could not be observed; `covered` says the adoption recorded
the conversation it covered. -/
def reading (current : Bool) (file : Option File) (covered : Bool) : Reading :=
  if current then .verified
  else if file ≠ some .matching then .unverified file
  else if covered then .outdated
  else .historical

theorem only_a_current_conclusion_reads_as_verified (current : Bool) (file : Option File)
    (covered : Bool) : reading current file covered = .verified ↔ current = true := by
  cases current
  · simp only [reading, Bool.false_eq_true, ite_false]
    constructor
    · intro h; split at h <;> (try split at h) <;> cases h
    · intro h; cases h
  · simp [reading]

theorem a_file_that_does_not_match_is_named_before_anything_else (file : Option File)
    (covered : Bool) (unmatched : file ≠ some .matching) :
    reading false file covered = .unverified file := by simp [reading, unmatched]

def File.word : File → String
  | .missing => "missing" | .matching => "matching" | .different => "different"

def Reading.label : Reading → String
  | .verified => "Current · verified"
  | .unverified file =>
    "File " ++ (match file with | some f => f.word | none => "unavailable") ++ " · unverified"
  | .outdated => "Outdated · input or evidence changed"
  | .historical => "Historical · coverage unknown"

/-- What a conclusion in progress is read as before the label it would have once settled. -/
def Standing.tag : Standing → String
  | .settled => "" | .progress => "In progress · "

/-- A proposal is offered for adoption only on its current basis and with its required critique. -/
def proposalLabel (standing : Standing) (current ready : Bool) : String :=
  standing.tag ++ (
    if !current then "Historical proposal"
    else if ready then "Ready for adoption"
    else "Independent critique incomplete")

theorem a_proposal_past_its_basis_is_never_offered_for_adoption (ready : Bool) :
    proposalLabel .settled false ready = "Historical proposal" := by simp [proposalLabel, Standing.tag]

theorem a_proposal_in_progress_is_labelled_so (current ready : Bool) :
    proposalLabel .progress current ready = "In progress · " ++ proposalLabel .settled current ready := by
  simp [proposalLabel, Standing.tag]

/-- `required` is the number of independent critiques the proposal selected, if it recorded one. -/
def critiqueLabel (required : Option Nat) (ready : Bool) : String :=
  if required == some 0 then "Independent critique not selected"
  else if ready then "Required critique recorded"
  else "Required critique incomplete"

theorem an_unrecorded_selection_is_not_read_as_none_selected (ready : Bool) :
    critiqueLabel none ready ≠ "Independent critique not selected" := by
  cases ready <;> decide

theorem any_selected_critique_reads_as_an_unrecorded_selection_does (count : Nat) (ready : Bool) :
    critiqueLabel (some (count + 1)) ready = critiqueLabel none ready := by simp [critiqueLabel]

def combinations : List (Bool × Bool × Bool × Bool × Bool × File) :=
  [false,true].flatMap fun c => [false,true].flatMap fun p => [false,true].flatMap fun m =>
  [false,true].flatMap fun a => [false,true].flatMap fun r => files.map fun f => (c,p,m,a,r,f)

def readable : String :=
  "A conclusion proposed while its task is still running, waiting or reported stands in progress and one proposed after acceptance stands settled; the server derives which from the task's phase and nobody states it. A conclusion in progress holds for a task that is neither accepted nor cancelled, and a settled one for an accepted task with its delivered report. Both are current only while the whole conversation and every revision they were proposed on are unchanged, so a message sent afterwards makes the conclusion in progress outdated until a new one is proposed. A settled conclusion proposed after acceptance follows the one in progress as its previous adoption.\n\n" ++
  "Publication recovery rechecks the current target/task, previous adoption, exact conversation coverage, original authority and required independent review before writing or adopting the planned file. Missing facts, including legacy unknown coverage, cannot authorize adoption. A completed historical receipt is not a new pending effect.\n\n" ++
  "| Current basis | Same previous | Coverage current | Authority valid | Review ready | File | Decision |\n|---|---|---|---|---|---|---|\n" ++
  String.join (combinations.map fun (c,p,m,a,r,f) => s!"| {c} | {p} | {m} | {a} | {r} | {f.name} | {(decide c p m a r f).name} |\n")

/-- The words an adopted conclusion is shown with. -/
def conclusionLabel (standing : Standing) (current : Bool) (file : Option File) (covered : Bool) : String :=
  standing.tag ++ (reading current file covered).label

theorem a_settled_conclusion_reads_as_it_always_did (current : Bool) (file : Option File) (covered : Bool) :
    conclusionLabel .settled current file covered = (reading current file covered).label := by
  simp [conclusionLabel, Standing.tag]

theorem a_conclusion_in_progress_never_reads_as_settled (current : Bool) (file : Option File) (covered : Bool) :
    conclusionLabel .progress current file covered = "In progress · " ++ (reading current file covered).label := by
  simp [conclusionLabel, Standing.tag]

/-- Whether a Decisions Made section is required: only when answered decisions exist. Rust reads
`hasAnswered` from the answered question·answer records on the thread. -/
def decisionsSectionRequired (hasAnswered : Bool) : Bool := hasAnswered

/-- Whether the published page carries a complete Decisions Made section. Rust supplies both bools:
`sectionPresent` says the frozen content holds the heading, `allAnsweredListed` says every answered
question appears after it with its answer and source reference (containment is a heuristic, named as
such, not a proof of sense). The server injects the canonical section, so a stub cannot pass. -/
def decisionsReady (sectionPresent allAnsweredListed : Bool) : Bool :=
  sectionPresent && allAnsweredListed

theorem a_decisions_section_is_required_exactly_with_answered_decisions (hasAnswered : Bool) :
    decisionsSectionRequired hasAnswered = hasAnswered := by simp [decisionsSectionRequired]

theorem a_complete_decisions_section_is_exactly_both (sectionPresent allAnsweredListed : Bool) :
    decisionsReady sectionPresent allAnsweredListed = true ↔
      sectionPresent = true ∧ allAnsweredListed = true := by
  cases sectionPresent <;> cases allAnsweredListed <;> simp [decisionsReady]

theorem a_stub_section_without_every_answer_is_not_ready (sectionPresent : Bool) :
    decisionsReady sectionPresent false = false := by simp [decisionsReady]

rust_module rules where
  emit_type File
  emit_type Decision
  emit_fn decide
  emit_type Standing
  emit_fn standingOf
  emit_fn taskHolds
  emit_type Reading
  emit_fn reading
  emit_fn File.word
  emit_fn Reading.label
  emit_fn Standing.tag
  emit_fn conclusionLabel
  emit_fn proposalLabel
  emit_fn critiqueLabel
  emit_fn decisionsSectionRequired
  emit_fn decisionsReady

def rustSource : String :=
  "// Generated from journal/spec/Publication.lean.\n" ++
  "pub const RULES: &str = " ++ (Lean.Json.str readable).compress ++ ";\n\n" ++ rules.rust

def tlaBool (value : Bool) := if value then "TRUE" else "FALSE"
def tlaSource : String :=
  "---- MODULE PublicationRules ----\n" ++
  "Decide(current, previous, covered, authorized, reviewed, file) == CASE\n" ++
  String.intercalate "\n  [] " (combinations.map fun (c,p,m,a,r,f) =>
    "    current = " ++ tlaBool c ++ " /\\ previous = " ++ tlaBool p ++ " /\\ covered = " ++ tlaBool m ++
    " /\\ authorized = " ++ tlaBool a ++ " /\\ reviewed = " ++ tlaBool r ++ " /\\ file = \"" ++ f.name.toLower ++ "\" -> \"" ++ (decide c p m a r f).name.toLower ++ "\"") ++ "\n====\n"

end AcPublication
