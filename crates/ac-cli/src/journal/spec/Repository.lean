import Lean
import Translate
namespace AcRepository

/-- The repository this checkout is, and the one every record made before repositories existed
belongs to. -/
def home : String := "ac"

/-- Words an address already uses in the place of a repository's name. -/
def reservedSlug (slug : String) : Bool := slug == "other" || slug == "design" || slug == "api"

/-- Whether a name may be a repository's slug: lowercase letters, digits and single hyphens that
begin with a letter (`shape`, from the provider-kind grammar), and none of the words addresses
already use. A slug never holds a colon, so no board key is a slug. -/
def slug (shape : Bool) (name : String) : Bool := shape && !reservedSlug name

theorem a_reserved_word_is_never_a_slug (shape : Bool) (name : String)
    (reserved : reservedSlug name = true) : slug shape name = false := by simp [slug, reserved]

/-- The repository a task belongs to: the one it names, else its goal's, else the home repository.
A record made before repositories existed names none, so it belongs to the home repository without
being rewritten. -/
def repositoryOf (task mission : Option String) : String :=
  match task with
  | some named => named
  | none => match mission with
    | some named => named
    | none => home

theorem a_task_that_names_a_repository_belongs_to_it (named : String) (mission : Option String) :
    repositoryOf (some named) mission = named := by simp [repositoryOf]

theorem a_task_without_a_name_belongs_to_its_goals_repository (named : String) :
    repositoryOf none (some named) = named := by simp [repositoryOf]

theorem a_record_that_names_nothing_belongs_to_the_home_repository :
    repositoryOf none none = home := by simp [repositoryOf]

/-- What the first segment of an address under the company's base is: a registered repository,
a board of the company's old addresses (it holds a colon, or is `other`), or neither. -/
inductive Segment where
  | repository | board | missing
  deriving Repr, DecidableEq

def segment (listed board : Bool) : Segment :=
  if listed then .repository else if board then .board else .missing

theorem a_listed_slug_is_a_repository_even_if_it_looks_like_a_board (board : Bool) :
    segment true board = .repository := by simp [segment]

theorem an_unlisted_board_key_is_an_old_address (board : Bool) (unlisted : board = true) :
    segment false board = .board := by simp [segment, unlisted]

/-- The key of an area's whiteboard: areas belong to a repository, and two repositories may name
the same area. The colon keeps it from being a slug. -/
def areaKey (repository area : String) : String := "area:" ++ repository ++ ":" ++ area

theorem an_area_key_starts_with_its_kind (repository area : String) :
    areaKey repository area = "area:" ++ repository ++ ":" ++ area := rfl

def Segment.name : Segment → String
  | .repository => "repository" | .board => "board" | .missing => "missing"

/-- A placement names a single entry in the goal repository's own catalogue. -/
def listedArea (area : String) (catalogue : List String) : Bool :=
  (catalogue.filter (· == area)).length == 1

def mayPlace (commander main current listed : Bool) : Bool :=
  (commander || main) && current && listed

theorem placement_requires_an_author_and_the_current_choice_and_area (commander main current listed : Bool) :
    mayPlace commander main current listed = true ↔
      (commander = true ∨ main = true) ∧ current = true ∧ listed = true := by
  simp [mayPlace, and_assoc]

theorem an_ambiguous_area_is_refused (area : String) :
    listedArea area [area, area] = false := by simp [listedArea]

/-- A revision marks an explicit edit, including clearing a name. Area moves preserve it. -/
def editsTitle (revision : Option Nat) : Bool := revision.isSome

def validTitleEdit (revision : Option Nat) (current : Nat) (named : Bool) : Bool :=
  match revision with
  | some expected => expected == current
  | none => !named

def goalTitle (revision current : Nat) (display : Option String) (original : String) : String :=
  match display with
  | some title => if revision == current then title else original
  | none => original

theorem revised_mission_owns_its_title (revision current : Nat) (display : Option String)
    (original : String) (changed : revision ≠ current) :
    goalTitle revision current display original = original := by
  cases display <;> simp [goalTitle, changed]

/-- File access requires the commander and a registered, locally mapped checkout. -/
def fileAccess (commander registered checkout : Bool) : Bool := commander && registered && checkout

/-- A new temporary terminal is limited to the commander, a single resolved registered
repository, its local checkout and a local Overlord daemon. Existing receipts are read separately. -/
def terminalAccess (commander registered checkout localDaemon unambiguous : Bool) : Bool :=
  commander && registered && checkout && localDaemon && unambiguous

theorem terminal_access_requires_commander (registered checkout localDaemon unambiguous : Bool) :
    terminalAccess false registered checkout localDaemon unambiguous = false := by simp [terminalAccess]

theorem terminal_access_requires_a_local_daemon (commander registered checkout unambiguous : Bool) :
    terminalAccess commander registered checkout false unambiguous = false := by simp [terminalAccess]

/-- Each filesystem component is normal and visible; the OS must separately refuse symlinks. -/
def fileComponent (normal hidden : Bool) : Bool := normal && !hidden

theorem a_worker_cannot_access_files (registered checkout : Bool) :
    fileAccess false registered checkout = false := by simp [fileAccess]

theorem a_hidden_component_is_denied (normal : Bool) :
    fileComponent normal true = false := by simp [fileComponent]

/-- Replacing the target can withdraw an unclaimed request. An uncertain claim blocks both actions. -/
def releaseIdle (current replacing : Bool) (status : String) : Bool :=
  current && (status == "idle" || status == "confirmed" || status == "different" || (replacing && status == "requested"))

/-- The first claim puts a release in doubt, even before contacting the provider. -/
def releaseStep (executor host current claiming : Bool) (status : String) : Bool :=
  executor && host && current && status == (if claiming then "requested" else "uncertain")

theorem uncertainty_blocks_reissue (executor host current replacing : Bool) :
    releaseIdle current replacing "uncertain" = false ∧
    releaseStep executor host current true "uncertain" = false := by
  simp [releaseIdle, releaseStep]

def releaseResult (revision observed : String) : String :=
  if revision == observed then "confirmed" else "different"

theorem confirmed_only_by_readback (revision observed : String) :
    releaseResult revision observed = "confirmed" ↔ revision = observed := by
  simp [releaseResult]

rust_module rules where
  emit_fn releaseIdle
  emit_fn releaseStep
  emit_fn releaseResult
  emit_fn fileAccess
  emit_fn terminalAccess
  emit_fn fileComponent
  emit_fn home
  emit_fn reservedSlug
  emit_fn slug
  emit_fn repositoryOf
  emit_fn areaKey
  emit_fn listedArea
  emit_fn mayPlace
  emit_fn editsTitle
  emit_fn validTitleEdit
  emit_fn goalTitle

/-- Only an unambiguous page name can stand in for an omitted decision subject. -/
def inferPage (explicitSubject uniqueTitle : Bool) : Bool := !explicitSubject && uniqueTitle

theorem an_explicit_subject_never_falls_back_to_text (uniqueTitle : Bool) :
    inferPage true uniqueTitle = false := by simp [inferPage]

/-- An indexed code span is a single name, even when it names multiple documents.
A checkout supplies the repository for paths written in its own documents. -/
def codeReference (inCheckout path indexed : Bool) : String :=
  if path && (inCheckout || !indexed) then "path" else if indexed then "name" else "scan"

theorem indexed_code_in_an_article_never_falls_back (path : Bool) :
    codeReference false path true = "name" := by simp [codeReference]

theorem a_path_in_a_checkout_stays_in_that_checkout (indexed : Bool) :
    codeReference true true indexed = "path" := by simp [codeReference]

def bools : List Bool := [false, true]

def segmentTs : String :=
  "export const segments = [" ++ String.intercalate ", " (bools.flatMap fun l => bools.map fun b => "'" ++ (segment l b).name ++ "'") ++ "] as const;\n" ++
  "export type Segment = typeof segments[number];\n" ++
  "/** What the first segment of an address is: a registered repository, a board of an old address, or neither. */\n" ++
  "export function segment(listed: boolean, board: boolean): Segment {\n" ++
  "  return segments[Number(listed) * 2 + Number(board)]!;\n}\n"

def inferPageTs : String :=
  "const inferred = [" ++ String.intercalate ", " (bools.flatMap fun e => bools.map fun u => toString (inferPage e u)) ++ "] as const;\n" ++
  "export function inferPage(explicitSubject: boolean, uniqueTitle: boolean): boolean {\n" ++
  "  return inferred[Number(explicitSubject) * 2 + Number(uniqueTitle)]!;\n}\n"

def codeReferenceTs : String :=
  "const references = [" ++ String.intercalate ", " (bools.flatMap fun c => bools.flatMap fun p => bools.map fun i => "'" ++ codeReference c p i ++ "'") ++ "] as const;\n" ++
  "export function codeReference(inCheckout: boolean, path: boolean, indexed: boolean) {\n" ++
  "  return references[Number(inCheckout) * 4 + Number(path) * 2 + Number(indexed)]!;\n}\n"

def homeTs : String :=
  "export const home = '" ++ home ++ "';\n"

def tsSource : String :=
  "// Generated from journal/spec/Repository.lean.\n" ++ segmentTs ++ inferPageTs ++
    codeReferenceTs ++ homeTs

def rustSource : String :=
  "// Generated from journal/spec/Repository.lean.\n" ++ rules.rust

end AcRepository
