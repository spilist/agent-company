import Lean
import Translate

namespace AcPublication

inductive File where
  | missing | matching | different
  deriving Repr, DecidableEq, BEq

inductive Decision where
  | write | adopt | conflict | superseded
  deriving Repr, DecidableEq, BEq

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

def files : List File := [.missing, .matching, .different]
def File.name : File → String
  | .missing => "Missing" | .matching => "Matching" | .different => "Different"
def Decision.name : Decision → String
  | .write => "Write" | .adopt => "Adopt" | .conflict => "Conflict" | .superseded => "Superseded"
def decisions : List Decision := [.write, .adopt, .conflict, .superseded]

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

/-- A proposal is offered for adoption only on its current basis and with its required critique. -/
def proposalLabel (current ready : Bool) : String :=
  if !current then "Historical proposal"
  else if ready then "Ready for adoption"
  else "Independent critique incomplete"

theorem a_proposal_past_its_basis_is_never_offered_for_adoption (ready : Bool) :
    proposalLabel false ready = "Historical proposal" := by simp [proposalLabel]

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
  "Publication recovery rechecks the current target/task, previous adoption, exact conversation coverage, original authority and required independent review before writing or adopting the planned file. Missing facts, including legacy unknown coverage, cannot authorize adoption. A completed historical receipt is not a new pending effect.\n\n" ++
  "| Current basis | Same previous | Coverage current | Authority valid | Review ready | File | Decision |\n|---|---|---|---|---|---|---|\n" ++
  String.join (combinations.map fun (c,p,m,a,r,f) => s!"| {c} | {p} | {m} | {a} | {r} | {f.name} | {(decide c p m a r f).name} |\n")

/-- The words an adopted conclusion is shown with. -/
def conclusionLabel (current : Bool) (file : Option File) (covered : Bool) : String :=
  (reading current file covered).label

rust_module rules where
  emit_type File
  emit_type Decision
  emit_fn decide
  emit_type Reading
  emit_fn reading
  emit_fn File.word
  emit_fn Reading.label
  emit_fn conclusionLabel
  emit_fn proposalLabel
  emit_fn critiqueLabel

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
