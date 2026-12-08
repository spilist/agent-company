import Lean

namespace AcDuty

/-- What the controller sees of a standing condition: its reported level, unknown when its
reporter has gone quiet, or `absent` once its reporter no longer names it. -/
inductive Seen where
  | ok | attention | unknown | absent
  deriving DecidableEq, Repr

inductive Cause where
  | attention | unknown
  deriving DecidableEq, Repr

inductive Change where
  | none | begin (cause : Cause) | finish
  deriving DecidableEq, Repr

inductive Telling where
  | nothing | owner | main
  deriving DecidableEq, Repr

def seens : List Seen := [.ok, .attention, .unknown, .absent]
def bools : List Bool := [false, true]

def Seen.name : Seen → String
  | .ok => "Ok" | .attention => "Attention" | .unknown => "Unknown" | .absent => "Absent"
def Cause.name : Cause → String
  | .attention => "Attention" | .unknown => "Unknown"
def Change.rust : Change → String
  | .none => "Change::None" | .begin cause => s!"Change::Begin(Cause::{cause.name})" | .finish => "Change::Finish"
def Change.tla : Change → String
  | .none => "none" | .begin _ => "begin" | .finish => "finish"
def Telling.name : Telling → String
  | .nothing => "Nothing" | .owner => "Owner" | .main => "Main"

/-- How long a condition may stay unknown before that is an occurrence, when its reporter states
no time of its own. -/
def defaultUnknownSeconds : Nat := 900
def maximumUnknownSeconds : Nat := 86400
/-- The count that is read covers this many days, and the record keeps more than that. -/
def countDays : Nat := 7
def keptDays : Nat := 35
def keptRows : Nat := 2000

def validUnknownSeconds (seconds : Nat) : Bool := 1 ≤ seconds && seconds ≤ maximumUnknownSeconds

/-- Unknown has lasted once it is older than the stated time. -/
def lasting (age limit : Nat) : Bool := limit < age

theorem unknown_within_the_stated_time_has_not_lasted (age limit : Nat) (within : age ≤ limit) :
    lasting age limit = false := by simp [lasting]; omega

theorem lasting_unknown_stays_lasting (age later limit : Nat) (lasted : lasting age limit = true)
    (after : age ≤ later) : lasting later limit = true := by simp [lasting] at *; omega

/-- What one sight of a condition does to its occurrence. An occurrence begins when a condition
with none is seen at attention, or has stayed unknown longer than the stated time. It ends when
the condition is reported fine or is no longer reported at all. -/
def change (active : Bool) (seen : Seen) (lasted : Bool) : Change :=
  match active, seen with
  | false, .attention => .begin .attention
  | false, .unknown => if lasted then .begin .unknown else .none
  | true, .ok => .finish
  | true, .absent => .finish
  | _, _ => .none

theorem attention_begins_an_occurrence (lasted : Bool) :
    change false .attention lasted = .begin .attention := by cases lasted <;> rfl

theorem lasting_unknown_begins_an_occurrence : change false .unknown true = .begin .unknown := by rfl

theorem brief_unknown_begins_nothing : change false .unknown false = .none := by rfl

theorem a_passage_through_unknown_does_not_end_an_occurrence (lasted : Bool) :
    change true .unknown lasted = .none := by cases lasted <;> rfl

theorem attention_again_is_the_same_occurrence (lasted : Bool) :
    change true .attention lasted = .none := by cases lasted <;> rfl

theorem only_fine_or_absence_ends_an_occurrence (active : Bool) (seen : Seen) (lasted : Bool)
    (ended : change active seen lasted = .finish) : active = true ∧ (seen = .ok ∨ seen = .absent) := by
  cases active <;> cases seen <;> cases lasted <;> simp_all [change]

theorem a_fine_condition_without_an_occurrence_changes_nothing (lasted : Bool) :
    change false .ok lasted = .none := by cases lasted <;> rfl

/-- Whether an occurrence has an owner: the session its reporter's check file names, unless that
session is unknown to the workspace, is gone, or is main. -/
def owner (named known gone main : Bool) : Bool := named && known && !gone && !main

theorem main_owns_no_occurrence (named known gone : Bool) : owner named known gone true = false := by
  simp [owner]

theorem a_gone_session_owns_no_occurrence (named known main : Bool) :
    owner named known true main = false := by simp [owner]

theorem an_unknown_session_owns_no_occurrence (named gone main : Bool) :
    owner named false gone main = false := by simp [owner]

theorem an_unnamed_owner_is_none (known gone main : Bool) : owner false known gone main = false := by
  simp [owner]

theorem a_present_named_session_owns : owner true true false false = true := by rfl

/-- What the reporter does about an occurrence: tell its owner, tell main when it has none, and
nothing once it has been told or has ended. -/
def tell (active told owned : Bool) : Telling :=
  if !active || told then .nothing else if owned then .owner else .main

theorem a_told_occurrence_is_not_told_again (active owned : Bool) : tell active true owned = .nothing := by
  cases active <;> rfl

theorem an_ended_occurrence_is_not_told (told owned : Bool) : tell false told owned = .nothing := by
  cases told <;> rfl

theorem an_ownerless_occurrence_reaches_main : tell true false false = .main := by rfl

theorem an_owned_occurrence_reaches_its_owner : tell true false true = .owner := by rfl

/-- The board shows an occurrence as waiting while it is open and no owner has been told. -/
def waiting (active toldOwner : Bool) : Bool := active && !toldOwner

theorem an_ended_occurrence_never_waits (toldOwner : Bool) : waiting false toldOwner = false := by rfl

theorem an_occurrence_told_to_its_owner_does_not_wait (active : Bool) : waiting active true = false := by
  cases active <;> rfl

/-- One condition's record: whether an occurrence is open, whether it was told, and how many
occurrences began and how many posts were made. -/
structure Record where
  active : Bool
  told : Bool
  begun : Nat
  posts : Nat
  deriving DecidableEq, Repr

inductive Event where
  | sight (seen : Seen) (lasted : Bool)
  | act (owned : Bool)
  deriving DecidableEq, Repr

def apply (r : Record) : Event → Record
  | .sight seen lasted =>
    match change r.active seen lasted with
    | .begin _ => { r with active := true, told := false, begun := r.begun + 1 }
    | .finish => { r with active := false }
    | .none => r
  | .act owned =>
    match tell r.active r.told owned with
    | .nothing => r
    | _ => { r with told := true, posts := r.posts + 1 }

def run (r : Record) (events : List Event) : Record := events.foldl apply r

def start : Record := ⟨false, false, 0, 0⟩

/-- A post still owed to an open occurrence that nobody was told about. -/
def owed (r : Record) : Nat := if r.active && !r.told then 1 else 0

theorem a_step_keeps_posts_within_occurrences (r : Record) (event : Event)
    (within : r.posts + owed r ≤ r.begun) : (apply r event).posts + owed (apply r event) ≤ (apply r event).begun := by
  obtain ⟨active, told, begun, posts⟩ := r
  cases event with
  | sight seen lasted =>
    cases active <;> cases told <;> cases seen <;> cases lasted <;>
      simp_all [apply, change, owed] <;> omega
  | act owned =>
    cases active <;> cases told <;> cases owned <;> simp_all [apply, tell, owed] <;> omega

theorem posts_stay_within_occurrences (events : List Event) (r : Record)
    (within : r.posts + owed r ≤ r.begun) : (run r events).posts + owed (run r events) ≤ (run r events).begun := by
  induction events generalizing r with
  | nil => exact within
  | cons event rest step => exact step (apply r event) (a_step_keeps_posts_within_occurrences r event within)

/-- However sights and the reporter's acts interleave, there is at most one post per occurrence. -/
theorem one_post_per_occurrence (events : List Event) : (run start events).posts ≤ (run start events).begun := by
  have h := posts_stay_within_occurrences events start (by decide)
  omega

/-- A sight that reports neither fine nor absence. -/
def Event.keeps : Event → Bool
  | .sight .ok _ => false
  | .sight .absent _ => false
  | _ => true

theorem an_open_occurrence_stays_the_same_one (events : List Event) (r : Record)
    (isOpen : r.active = true) (calm : ∀ event ∈ events, event.keeps = true) :
    (run r events).active = true ∧ (run r events).begun = r.begun := by
  induction events generalizing r with
  | nil => exact ⟨isOpen, rfl⟩
  | cons event rest step =>
    have here : event.keeps = true := calm event (by simp)
    have next : (apply r event).active = true ∧ (apply r event).begun = r.begun := by
      obtain ⟨active, told, begun, posts⟩ := r
      cases event with
      | sight seen lasted =>
        cases seen <;> cases lasted <;> simp_all [apply, change, Event.keeps]
      | act owned => cases told <;> cases owned <;> simp_all [apply, tell]
    have rest' := step (apply r event) next.1 (fun e member => calm e (by simp [member]))
    exact ⟨rest'.1, by rw [show run r (event :: rest) = run (apply r event) rest from rfl, rest'.2, next.2]⟩

/-- Without a report of fine in between, levels in any order, unknown included, begin at most one
occurrence. -/
theorem without_a_fine_report_there_is_one_occurrence (events : List Event) (r : Record)
    (calm : ∀ event ∈ events, event.keeps = true) : (run r events).begun ≤ r.begun + 1 := by
  induction events generalizing r with
  | nil => simp [run]
  | cons event rest step =>
    have here : event.keeps = true := calm event (by simp)
    have later : ∀ e ∈ rest, e.keeps = true := fun e member => calm e (by simp [member])
    cases opened : (apply r event).active with
    | true =>
      have same := (an_open_occurrence_stays_the_same_one rest (apply r event) opened later).2
      have one : (apply r event).begun ≤ r.begun + 1 := by
        obtain ⟨active, told, begun, posts⟩ := r
        cases event with
        | sight seen lasted => cases active <;> cases seen <;> cases lasted <;> simp_all [apply, change]
        | act owned => cases active <;> cases told <;> cases owned <;> simp_all [apply, tell]
      rw [show run r (event :: rest) = run (apply r event) rest from rfl, same]
      exact one
    | false =>
      have none : (apply r event).begun = r.begun := by
        obtain ⟨active, told, begun, posts⟩ := r
        cases event with
        | sight seen lasted =>
          cases active <;> cases seen <;> cases lasted <;> simp_all [apply, change, Event.keeps]
        | act owned => cases active <;> cases told <;> cases owned <;> simp_all [apply, tell]
      have bound := step (apply r event) later
      rw [show run r (event :: rest) = run (apply r event) rest from rfl]
      omega

/-- The reporter acting twice in a row tells nobody the second time. -/
theorem nothing_is_told_when_nothing_changed (r : Record) (first second : Bool) :
    apply (apply r (.act first)) (.act second) = apply r (.act first) := by
  obtain ⟨active, told, begun, posts⟩ := r
  cases active <;> cases told <;> cases first <;> cases second <;> simp [apply, tell]

/-- The same level seen again, other than unknown crossing the stated time, changes nothing. -/
theorem a_repeated_sight_changes_nothing (r : Record) (seen : Seen) (lasted : Bool) :
    apply (apply r (.sight seen lasted)) (.sight seen lasted) = apply r (.sight seen lasted) := by
  obtain ⟨active, told, begun, posts⟩ := r
  cases active <;> cases seen <;> cases lasted <;> simp [apply, change]

/-- The record keeps an occurrence while it is recent enough and among the newest. -/
def kept (ageDays rank : Nat) : Bool := ageDays ≤ keptDays && rank < keptRows

theorem every_counted_occurrence_among_the_newest_is_kept (ageDays rank : Nat)
    (counted : ageDays ≤ countDays) (newest : rank < keptRows) : kept ageDays rank = true := by
  simp only [countDays, keptRows] at counted newest
  have recent : ageDays ≤ 35 := by omega
  simp [kept, keptDays, keptRows, recent, newest]

def readable : String :=
  "An occurrence of a standing condition begins when the condition is seen at attention, or has stayed unknown longer than the time its reporter states. It ends when the condition is reported fine or is no longer reported. A passage through unknown does not end it, so attention, unknown and attention again are one occurrence. Its owner is the session named in the reporter's check file unless that session is unknown, gone or main, in which case it has none. The reporter tells the owner once per occurrence, tells main once when there is no owner, and tells nobody about an occurrence that was told or has ended. The board shows an open occurrence as waiting until an owner has been told.\n"

def rustBool (value : Bool) : String := if value then "true" else "false"

def rustSource : String :=
  "// Generated from workspace/duty/spec/Duty.lean.\n" ++
  "pub const RULES: &str = " ++ (Lean.Json.str readable).compress ++ ";\n" ++
  s!"pub const DEFAULT_UNKNOWN_SECONDS: u64 = {defaultUnknownSeconds};\n" ++
  s!"pub const MAXIMUM_UNKNOWN_SECONDS: u64 = {maximumUnknownSeconds};\n" ++
  s!"pub const COUNT_DAYS: u64 = {countDays};\npub const KEPT_DAYS: u64 = {keptDays};\npub const KEPT_ROWS: u64 = {keptRows};\n\n" ++
  "#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub enum Seen {\n" ++
  String.join (seens.map fun s => "    " ++ s.name ++ ",\n") ++ "}\n\n" ++
  "#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub enum Cause {\n    Attention,\n    Unknown,\n}\n\n" ++
  "impl Cause {\n    pub fn name(self) -> &'static str {\n        match self {\n" ++
  "            Self::Attention => \"attention\",\n            Self::Unknown => \"unknown\",\n        }\n    }\n}\n\n" ++
  "#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub enum Change {\n    None,\n    Begin(Cause),\n    Finish,\n}\n\n" ++
  "#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub enum Telling {\n    Nothing,\n    Owner,\n    Main,\n}\n\n" ++
  "pub fn valid_unknown_seconds(seconds: u64) -> bool {\n    (1..=MAXIMUM_UNKNOWN_SECONDS).contains(&seconds)\n}\n\n" ++
  "/// Unknown has lasted once it is older than the stated time.\npub fn lasting(age_seconds: u64, limit_seconds: u64) -> bool {\n    limit_seconds < age_seconds\n}\n\n" ++
  "/// What one sight of a condition does to its occurrence.\n#[rustfmt::skip]\npub fn change(active: bool, seen: Seen, lasted: bool) -> Change {\n" ++
  "    match (active, seen, lasted) {\n" ++
  String.join (bools.flatMap fun a => seens.flatMap fun s => bools.map fun l =>
    s!"        ({rustBool a}, Seen::{s.name}, {rustBool l}) => {(change a s l).rust},\n") ++
  "    }\n}\n\n" ++
  "/// Whether the session a check names owns its occurrences.\n#[rustfmt::skip]\npub fn owner(named: bool, known: bool, gone: bool, main: bool) -> bool {\n" ++
  "    match (named, known, gone, main) {\n" ++
  String.join (bools.flatMap fun n => bools.flatMap fun k => bools.flatMap fun g => bools.map fun m =>
    s!"        ({rustBool n}, {rustBool k}, {rustBool g}, {rustBool m}) => {rustBool (owner n k g m)},\n") ++
  "    }\n}\n\n" ++
  "/// Whom the reporter tells about an occurrence.\n#[rustfmt::skip]\npub fn tell(active: bool, told: bool, owned: bool) -> Telling {\n" ++
  "    match (active, told, owned) {\n" ++
  String.join (bools.flatMap fun a => bools.flatMap fun t => bools.map fun o =>
    s!"        ({rustBool a}, {rustBool t}, {rustBool o}) => Telling::{(tell a t o).name},\n") ++
  "    }\n}\n\n" ++
  "/// Whether the board shows an occurrence as waiting.\n#[rustfmt::skip]\npub fn waiting(active: bool, told_owner: bool) -> bool {\n" ++
  "    match (active, told_owner) {\n" ++
  String.join (bools.flatMap fun a => bools.map fun t =>
    s!"        ({rustBool a}, {rustBool t}) => {rustBool (waiting a t)},\n") ++
  "    }\n}\n"

def tlaBool (value : Bool) := if value then "TRUE" else "FALSE"

def tlaSource : String :=
  "---- MODULE DutyRules ----\n" ++
  "Change(active, seen, lasted) == CASE\n" ++
  String.intercalate "\n  [] " (bools.flatMap fun a => seens.flatMap fun s => bools.map fun l =>
    "    active = " ++ tlaBool a ++ " /\\ seen = \"" ++ s.name.toLower ++ "\" /\\ lasted = " ++ tlaBool l ++
    " -> \"" ++ (change a s l).tla ++ "\"") ++ "\n" ++
  "Tell(active, told, owned) == CASE\n" ++
  String.intercalate "\n  [] " (bools.flatMap fun a => bools.flatMap fun t => bools.map fun o =>
    "    active = " ++ tlaBool a ++ " /\\ told = " ++ tlaBool t ++ " /\\ owned = " ++ tlaBool o ++
    " -> \"" ++ (tell a t o).name.toLower ++ "\"") ++ "\n====\n"

end AcDuty
