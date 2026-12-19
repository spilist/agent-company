import Lean

namespace AcDocs

open Lean

def ciReusable (latestGreen sameTree : Bool) : Bool :=
  latestGreen && sameTree

def ciSkip (push verified : Bool) : Bool :=
  push && verified

theorem reuse_exact (push green same : Bool) :
    ciSkip push (ciReusable green same) = true ↔
      push = true ∧ green = true ∧ same = true := by
  simp [ciSkip, ciReusable]

def ciRun (draft skip : Bool) : Bool :=
  !draft && !skip

def ciSeed (skip changedOrUnknown : Bool) : Bool :=
  skip && changedOrUnknown

def ciInspect (pull run skip : Bool) : Bool :=
  (pull && run) || skip

def docsOnly (pull run known nonempty plain : Bool) : Bool :=
  pull && run && known && nonempty && plain

/-- If no path is needed, even an unknown diff cannot alter either decision. -/
theorem paths_irrelevant (pull run skip known nonempty plain changed : Bool)
    (unused : ciInspect pull run skip = false) :
    docsOnly pull run known nonempty plain = false ∧ ciSeed skip changed = false := by
  simp only [ciInspect, Bool.or_eq_false_iff] at unused
  simp [docsOnly, ciSeed, unused.1, unused.2]

def jobPasses (run docsProfile docsJob success skipped : Bool) : Bool :=
  success || (skipped && (!run || (docsProfile && !docsJob)))

def workflowAllowed (hasRun directCargo shellOverride : Bool) : Bool :=
  !shellOverride && (!hasRun || directCargo)

def dashboardFits (compressed : Nat) : Bool :=
  0 < compressed && compressed ≤ 102400

def browserWorkers : Nat := 4

/-- Zero keeps the suites serial. Count harness workers, not OS processes. -/
def parallelRust (cpus : Nat) : Nat :=
  if cpus < 10 then 0 else if cpus < 16 then cpus - browserWorkers else 12

def overlapSuites (explicitThreads : Bool) (threads : Nat) : Bool :=
  !explicitThreads && 0 < threads

/-- Reuse a passing local verification only for the same clean tree and environment, unless forced. -/
def verifyReuse (sameTree environmentClean clean notForced : Bool) : Bool :=
  sameTree && environmentClean && clean && notForced

theorem verify_reuse_iff (sameTree environmentClean clean notForced : Bool) :
    verifyReuse sameTree environmentClean clean notForced = true ↔
      sameTree = true ∧ environmentClean = true ∧ clean = true ∧ notForced = true := by
  simp [verifyReuse, and_assoc]

theorem parallel_rust_fills_budget (explicitThreads : Bool) (cpus : Nat) :
    (overlapSuites explicitThreads (parallelRust cpus) = true ↔ explicitThreads = false ∧ 10 ≤ cpus) ∧
    (10 ≤ cpus → 6 ≤ parallelRust cpus ∧ parallelRust cpus ≤ 12 ∧
      parallelRust cpus + browserWorkers ≤ cpus ∧
      (parallelRust cpus = 12 ∨ parallelRust cpus + browserWorkers = cpus)) := by
  by_cases small : cpus < 10
  · simp [parallelRust, overlapSuites, small, Nat.not_le_of_gt small]
  · by_cases medium : cpus < 16 <;>
      simp [overlapSuites, parallelRust, browserWorkers, small, medium, Nat.le_of_not_lt small] <;> omega

def pruneCache (main lean verify closedPull : Bool) (newer : Nat) : Bool :=
  closedPull || (main && ((lean && 2 ≤ newer) || (verify && 1 ≤ newer)))

def sourceAllowed (rust formal installShell svelte : Bool) : Bool :=
  rust || formal || installShell || svelte

def sourceWithin (found base head : Nat) : Bool :=
  found ≤ base && found ≤ head

theorem source_cannot_grow (found base head : Nat)
    (ok : sourceWithin found base head = true) : found ≤ base ∧ found ≤ head := by
  simpa [sourceWithin] using ok

def inventoryAccepts (found listed previous : Nat) : Bool :=
  found == listed && listed ≤ previous

theorem inventory_cannot_grow (found listed previous : Nat)
    (ok : inventoryAccepts found listed previous = true) : found ≤ previous := by
  simp [inventoryAccepts] at ok
  exact ok.1 ▸ ok.2

def publishMutation (requested fresh : Bool) : Bool := requested && fresh

def mutationFailed (invalid unlisted stale incomplete empty errors : Bool) : Bool :=
  invalid || unlisted || stale || incomplete || empty || errors

def mutationSucceeded (runnerOk fresh applied released : Bool) : Bool :=
  runnerOk && fresh && applied && released

/-- The daily test review reads clear only when the change since the reviewed commit was
observed and no changed test file is left unreviewed. -/
def testReviewClear (observed : Bool) (unreviewed : Nat) : Bool :=
  observed && unreviewed == 0

theorem test_review_clear_needs_observation (observed : Bool) (unreviewed : Nat)
    (clear : testReviewClear observed unreviewed = true) :
    observed = true ∧ unreviewed = 0 := by
  simpa [testReviewClear] using clear

/-- The reviewed commit moves only through an explicit review of an observed range that states
its reason. -/
def testReviewAdvances (observed reasoned : Bool) : Bool :=
  observed && reasoned

def lengthAccepts (lines : Nat) (record : Option Nat) : Bool :=
  match record with
  | none => lines ≤ 500
  | some n => lines ≤ 500 || lines ≤ n

theorem length_accepts_iff (lines : Nat) (record : Option Nat) :
    lengthAccepts lines record = true ↔
      (record = none ∧ lines ≤ 500) ∨ (∃ n, record = some n ∧ (lines ≤ 500 ∨ lines ≤ n)) := by
  cases record <;> simp [lengthAccepts]

def occurrences (line : String) (lines : List String) : Nat :=
  (lines.filter (· == line)).length

theorem occurrences_eq_count (line : String) (lines : List String) :
    occurrences line lines = lines.count line := by
  simp [occurrences, List.count_eq_length_filter]

def commentsAccept (lines record : List String) : Bool :=
  lines.all fun line => occurrences line lines ≤ occurrences line record

theorem comments_accept_iff (lines record : List String) :
    commentsAccept lines record = true ↔ ∀ line, lines.count line ≤ record.count line := by
  simp only [commentsAccept, occurrences_eq_count, List.all_eq_true, decide_eq_true_eq]
  constructor
  · intro held line
    by_cases present : line ∈ lines
    · exact held line present
    · simp [List.count_eq_zero_of_not_mem present]
  · intro held line _
    exact held line

theorem comments_accept_removal (lines fewer record : List String)
    (accepted : commentsAccept lines record = true) (removed : fewer.Sublist lines) :
    commentsAccept fewer record = true := by
  rw [comments_accept_iff] at *
  intro line
  exact Nat.le_trans (removed.count_le line) (accepted line)

theorem comments_accept_no_record (lines : List String) :
    commentsAccept lines [] = true ↔ lines = [] := by
  rw [comments_accept_iff]
  constructor
  · intro held
    cases lines with
    | nil => rfl
    | cons line rest => simpa using held line
  · intro empty line
    simp [empty]

def commentDirectives : List String :=
  ["@ts-expect-error", "@ts-ignore", "@ts-nocheck", "@ts-check", "oxlint-disable",
    "oxlint-enable", "eslint-disable", "eslint-enable", "svelte-ignore", "@vite-ignore",
    "<reference"]

abbrev Path := List String

inductive Shape where
  | object
  | array
  | keys (allowed : List String)
  | optional (shape : Shape)
  | text
  | choice (values : List String)
  | texts (minimum : Nat)
  | suffixFree (suffixes : List String)
  | atMost (limit : Nat)
  deriving Repr, DecidableEq

def read (doc : Json) : Path → Json
  | [] => doc
  | key :: rest => read (doc.getObjValD key) rest

def nonemptyText (value : Json) : Bool :=
  match value.getStr? with
  | .ok text => !text.trimAscii.isEmpty
  | .error _ => false

def Shape.holds (shape : Shape) (value : Json) : Bool :=
  match shape with
  | .object => value.getObj?.isOk
  | .array => value.getArr?.isOk
  | .keys allowed =>
    match value.getObj? with
    | .ok fields => fields.toList.all fun (key, _) => allowed.contains key
    | .error _ => false
  | .optional inner => value == Json.null || inner.holds value
  | .text => nonemptyText value
  | .choice values =>
    match value.getStr? with
    | .ok valueText => values.contains valueText
    | .error _ => false
  | .texts minimum =>
    match value.getArr? with
    | .ok values => minimum ≤ values.size && values.all nonemptyText
    | .error _ => false
  | .suffixFree suffixes =>
    match value.getStr? with
    | .ok name => !suffixes.any fun suffix => name.toLower.endsWith suffix
    | .error _ => false
  | .atMost limit =>
    match value.getNat? with
    | .ok size => size ≤ limit
    | .error _ => false

structure Rule where
  id : String
  path : Path
  shape : Shape
  conditions : List (Path × String) := []
  remedy : String
  deriving Repr, DecidableEq

def Rule.active (rule : Rule) (doc : Json) : Bool :=
  rule.conditions.all fun (path, value) => (read doc path).getStr?.toOption == some value

def Rule.holds (rule : Rule) (doc : Json) : Bool :=
  !rule.active doc || rule.shape.holds (read doc rule.path)

def failures (rules : List Rule) (doc : Json) : List Rule :=
  rules.filter fun rule => !rule.holds doc

def accepts (rules : List Rule) (doc : Json) : Bool :=
  (failures rules doc).isEmpty

theorem failure_iff (rules : List Rule) (doc : Json) (rule : Rule) :
    rule ∈ failures rules doc ↔ rule ∈ rules ∧ rule.holds doc = false := by
  simp [failures]

theorem accepts_iff (rules : List Rule) (doc : Json) :
    accepts rules doc = true ↔ ∀ rule ∈ rules, rule.holds doc = true := by
  simp [accepts, failures, List.filter_eq_nil_iff]

theorem strengthening (extra rules : List Rule) (doc : Json) :
    accepts (extra ++ rules) doc = true → accepts rules doc = true := by
  intro accepted
  apply (accepts_iff rules doc).2
  intro rule member
  exact (accepts_iff (extra ++ rules) doc).1 accepted rule (List.mem_append.mpr (Or.inr member))

def Shape.requirement : Shape → String
  | .object => "must be a YAML mapping."
  | .array => "must be a YAML list."
  | .keys allowed => s!"must be a mapping using only: {String.intercalate ", " allowed}."
  | .optional inner => s!"may be absent or null; otherwise it {inner.requirement}"
  | .text => "must contain nonblank text."
  | .choice values => s!"must be one of: {String.intercalate ", " values}."
  | .texts 0 => "must be a list of nonblank strings."
  | .texts 1 => "must be a nonempty list of nonblank strings."
  | .texts minimum => s!"must be a list of nonblank strings; minimum length: {minimum}."
  | .suffixFree suffixes => s!"must not end with: {String.intercalate ", " suffixes}."
  | .atMost limit => s!"must be a whole number no greater than {limit}."

def Rule.message (rule : Rule) : String :=
  let subject := if rule.path.isEmpty then "Metadata" else String.intercalate "." rule.path
  s!"{subject} {rule.shape.requirement} {rule.remedy} " ++
  "See docs/Documentation.md#metadata-and-links."

end AcDocs
