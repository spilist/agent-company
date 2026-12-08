import Lean

namespace AcDuty

/-- What the controller sees of a standing condition: its reported level, `silent` when its
reporter has gone quiet, or `absent` once its reporter no longer names it. -/
inductive Seen where
  | ok | attention | unknown | silent | absent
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

/-- Where an open occurrence stands: an owner was told, main was told, or nobody yet. -/
inductive Placement where
  | owner | main | waiting
  deriving DecidableEq, Repr

def seens : List Seen := [.ok, .attention, .unknown, .silent, .absent]
def bools : List Bool := [false, true]

def Seen.name : Seen → String
  | .ok => "Ok" | .attention => "Attention" | .unknown => "Unknown" | .silent => "Silent" | .absent => "Absent"
def Cause.name : Cause → String
  | .attention => "Attention" | .unknown => "Unknown"
def Change.rust : Change → String
  | .none => "Change::None" | .begin cause => s!"Change::Begin(Cause::{cause.name})" | .finish => "Change::Finish"
def Change.tla : Change → String
  | .none => "none" | .begin _ => "begin" | .finish => "finish"
def Telling.name : Telling → String
  | .nothing => "Nothing" | .owner => "Owner" | .main => "Main"
def Placement.name : Placement → String
  | .owner => "Owner" | .main => "Main" | .waiting => "Waiting"

/-- How long a condition may stay unknown before that is an occurrence, when its reporter states
no time of its own. -/
def defaultUnknownSeconds : Nat := 900
def maximumUnknownSeconds : Nat := 86400
/-- How long a condition must have been reported fine before its occurrence ends, when its
reporter states no time of its own. -/
def defaultSettleSeconds : Nat := 300
def maximumSettleSeconds : Nat := 86400
/-- The count that is read covers this many days, and the record keeps more than that. -/
def countDays : Nat := 7
def keptDays : Nat := 35
def keptRows : Nat := 2000

def validUnknownSeconds (seconds : Nat) : Bool := 1 ≤ seconds && seconds ≤ maximumUnknownSeconds
def validSettleSeconds (seconds : Nat) : Bool := seconds ≤ maximumSettleSeconds

/-- Fine has settled once it has been reported for the stated time. -/
def settling (age limit : Nat) : Bool := limit ≤ age

theorem fine_younger_than_the_settle_time_has_not_settled (age limit : Nat) (young : age < limit) :
    settling age limit = false := by simp [settling]; omega

theorem settled_fine_stays_settled (age later limit : Nat) (done : settling age limit = true)
    (after : age ≤ later) : settling later limit = true := by simp [settling] at *; omega

/-- Unknown has lasted once it is older than the stated time. -/
def lasting (age limit : Nat) : Bool := limit < age

theorem unknown_within_the_stated_time_has_not_lasted (age limit : Nat) (within : age ≤ limit) :
    lasting age limit = false := by simp [lasting]; omega

theorem lasting_unknown_stays_lasting (age later limit : Nat) (lasted : lasting age limit = true)
    (after : age ≤ later) : lasting later limit = true := by simp [lasting] at *; omega

/-- What one sight of a condition does to its occurrence. An occurrence begins when a condition
with none is seen at attention, or has stayed unknown longer than the stated time. It ends when
the condition has been reported fine for the settle time, or is no longer reported at all. A
reporter that went quiet neither begins nor ends it: that is the reporter's outage. -/
def change (active : Bool) (seen : Seen) (lasted settled : Bool) : Change :=
  match active, seen with
  | false, .attention => .begin .attention
  | false, .unknown => if lasted then .begin .unknown else .none
  | true, .ok => if settled then .finish else .none
  | true, .absent => .finish
  | _, _ => .none

theorem attention_begins_an_occurrence (lasted settled : Bool) :
    change false .attention lasted settled = .begin .attention := by cases lasted <;> cases settled <;> rfl

theorem lasting_unknown_begins_an_occurrence (settled : Bool) :
    change false .unknown true settled = .begin .unknown := by cases settled <;> rfl

theorem brief_unknown_begins_nothing (settled : Bool) : change false .unknown false settled = .none := by
  cases settled <;> rfl

theorem a_passage_through_unknown_does_not_end_an_occurrence (lasted settled : Bool) :
    change true .unknown lasted settled = .none := by cases lasted <;> cases settled <;> rfl

theorem attention_again_is_the_same_occurrence (lasted settled : Bool) :
    change true .attention lasted settled = .none := by cases lasted <;> cases settled <;> rfl

theorem a_settled_fine_report_ends_an_occurrence (lasted : Bool) :
    change true .ok lasted true = .finish := by cases lasted <;> rfl

theorem a_fine_report_within_the_settle_time_ends_nothing (lasted : Bool) :
    change true .ok lasted false = .none := by cases lasted <;> rfl

theorem absence_ends_an_occurrence (lasted settled : Bool) :
    change true .absent lasted settled = .finish := by cases lasted <;> cases settled <;> rfl

theorem a_silent_reporter_begins_and_ends_no_occurrence_of_a_condition (active lasted settled : Bool) :
    change active .silent lasted settled = .none := by cases active <;> cases lasted <;> cases settled <;> rfl

theorem only_settled_fine_or_absence_ends_an_occurrence (active : Bool) (seen : Seen) (lasted settled : Bool)
    (ended : change active seen lasted settled = .finish) :
    active = true ∧ ((seen = .ok ∧ settled = true) ∨ seen = .absent) := by
  cases active <;> cases seen <;> cases lasted <;> cases settled <;> simp_all [change]

theorem a_fine_condition_without_an_occurrence_changes_nothing (lasted settled : Bool) :
    change false .ok lasted settled = .none := by cases lasted <;> cases settled <;> rfl

/-- A reporter's outage is an occurrence of the reporter itself: it begins when the reporter has
been silent longer than the stated time and ends when it reports again. -/
def outage (active silent lasted settled : Bool) : Change :=
  change active (if silent then .unknown else .ok) lasted settled

theorem a_brief_outage_begins_nothing (settled : Bool) : outage false true false settled = .none := by
  cases settled <;> rfl

theorem a_lasting_outage_begins (settled : Bool) : outage false true true settled = .begin .unknown := by
  cases settled <;> rfl

theorem an_outage_begins_once (lasted settled : Bool) : outage true true lasted settled = .none := by
  cases lasted <;> cases settled <;> rfl

theorem a_returned_and_settled_reporter_ends_its_outage (lasted : Bool) :
    outage true false lasted true = .finish := by cases lasted <;> rfl

/-- A reporter that is back but has not yet reported for the settle time keeps its outage open,
so going down again is the same outage and no second post. -/
theorem a_reporter_back_within_the_settle_time_keeps_its_outage (lasted : Bool) :
    outage true false lasted false = .none := by cases lasted <;> rfl

theorem a_reporting_reporter_has_no_outage (lasted settled : Bool) : outage false false lasted settled = .none := by
  cases lasted <;> cases settled <;> rfl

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

/-- Where an open occurrence stands, from whether its post exists and whether that post went to
a conversation whose target is main. A post anywhere else went to an owner. -/
def placed (told toMain : Bool) : Placement :=
  if !told then .waiting else if toMain then .main else .owner

theorem an_untold_occurrence_waits (toMain : Bool) : placed false toMain = .waiting := by rfl

theorem a_post_to_main_is_no_owner : placed true true = .main := by rfl

theorem a_post_elsewhere_reached_an_owner : placed true false = .owner := by rfl

/-- What the board says beside an open occurrence; an owner's name follows the owner label. -/
def label (isOutage : Bool) : Placement → String
  | .owner => "told"
  | .main => if isOutage then "reporter silent · raised to main" else "no owner · raised to main"
  | .waiting => if isOutage then "reporter silent · waiting" else "no owner · waiting"

/-- One condition's record: whether an occurrence is open, whether it was told, and how many
occurrences began and how many posts were made. -/
structure Record where
  active : Bool
  told : Bool
  begun : Nat
  posts : Nat
  deriving DecidableEq, Repr

inductive Event where
  | sight (seen : Seen) (lasted settled : Bool)
  | act (owned : Bool)
  deriving DecidableEq, Repr

def apply (r : Record) : Event → Record
  | .sight seen lasted settled =>
    match change r.active seen lasted settled with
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
  | sight seen lasted settled =>
    cases active <;> cases told <;> cases seen <;> cases lasted <;> cases settled <;>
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

/-- A sight that reports neither settled fine nor absence. -/
def Event.keeps : Event → Bool
  | .sight .ok _ true => false
  | .sight .absent _ _ => false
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
      | sight seen lasted settled =>
        cases seen <;> cases lasted <;> cases settled <;> simp_all [apply, change, Event.keeps]
      | act owned => cases told <;> cases owned <;> simp_all [apply, tell]
    have rest' := step (apply r event) next.1 (fun e member => calm e (by simp [member]))
    exact ⟨rest'.1, by rw [show run r (event :: rest) = run (apply r event) rest from rfl, rest'.2, next.2]⟩

/-- Without a settled report of fine in between, levels in any order begin at most one occurrence:
neither a passage through unknown nor a flap to fine shorter than the settle time makes a second. -/
theorem without_a_settled_fine_report_there_is_one_occurrence (events : List Event) (r : Record)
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
        | sight seen lasted settled =>
          cases active <;> cases seen <;> cases lasted <;> cases settled <;> simp_all [apply, change]
        | act owned => cases active <;> cases told <;> cases owned <;> simp_all [apply, tell]
      rw [show run r (event :: rest) = run (apply r event) rest from rfl, same]
      exact one
    | false =>
      have none : (apply r event).begun = r.begun := by
        obtain ⟨active, told, begun, posts⟩ := r
        cases event with
        | sight seen lasted settled =>
          cases active <;> cases seen <;> cases lasted <;> cases settled <;> simp_all [apply, change, Event.keeps]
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
theorem a_repeated_sight_changes_nothing (r : Record) (seen : Seen) (lasted settled : Bool) :
    apply (apply r (.sight seen lasted settled)) (.sight seen lasted settled) = apply r (.sight seen lasted settled) := by
  obtain ⟨active, told, begun, posts⟩ := r
  cases active <;> cases seen <;> cases lasted <;> cases settled <;> simp [apply, change]

/-- A flap to fine and back inside the settle time leaves the record as attention alone would. -/
theorem a_flap_shorter_than_the_settle_time_begins_no_second_occurrence (r : Record) (lasted : Bool)
    (isOpen : r.active = true) :
    (run r [.sight .ok lasted false, .sight .attention lasted false]).begun = r.begun := by
  obtain ⟨active, told, begun, posts⟩ := r
  cases lasted <;> simp_all [run, apply, change]

/-- The record keeps an occurrence while it is recent enough and among the newest. -/
def kept (ageDays rank : Nat) : Bool := ageDays ≤ keptDays && rank < keptRows

theorem every_counted_occurrence_among_the_newest_is_kept (ageDays rank : Nat)
    (counted : ageDays ≤ countDays) (newest : rank < keptRows) : kept ageDays rank = true := by
  simp only [countDays, keptRows] at counted newest
  have recent : ageDays ≤ 35 := by omega
  simp [kept, keptDays, keptRows, recent, newest]

theorem nothing_old_or_beyond_the_count_is_kept (ageDays rank : Nat) (isKept : kept ageDays rank = true) :
    ageDays ≤ keptDays ∧ rank < keptRows := by
  simp only [kept, Bool.and_eq_true, decide_eq_true_eq] at isKept
  exact isKept

/-- Request keys that begin with `duty-` are reserved for the posts of this rule. -/
def reservedPrefix : List Char := "duty-".toList
def keyPrefix : List Char := "duty-occurrence-".toList

/-- The key of the one post about an occurrence: the occurrence's number, then its author. The
number comes first so that where it ends is unambiguous whatever the author is called. -/
def keyOf (digits author : List Char) : List Char := keyPrefix ++ digits ++ '-' :: author

/-- Whether a key is the actor's own post key: the prefix, at least one digit, a hyphen, and
exactly the actor's name. -/
def ownKey (actor key : List Char) : Bool :=
  let digits := (key.drop keyPrefix.length).takeWhile Char.isDigit
  !digits.isEmpty && key == keyOf digits actor

/-- Whether an actor may use a request key: any key outside the reserved prefix, and inside it
only its own post key. -/
def keyAllowed (actor key : List Char) : Bool :=
  !reservedPrefix.isPrefixOf key || ownKey actor key

theorem digits_end_at_the_hyphen (digits rest : List Char) (numeric : ∀ c ∈ digits, c.isDigit = true) :
    (digits ++ '-' :: rest).takeWhile Char.isDigit = digits := by
  induction digits with
  | nil => simp [show ('-' : Char).isDigit = false by decide]
  | cons head tail step =>
    have first : head.isDigit = true := numeric head (by simp)
    simp [first, step (fun c member => numeric c (by simp [member]))]

theorem the_number_of_a_key_is_read_back (digits author : List Char) (numeric : ∀ c ∈ digits, c.isDigit = true) :
    ((keyOf digits author).drop keyPrefix.length).takeWhile Char.isDigit = digits := by
  simp [keyOf, digits_end_at_the_hyphen digits author numeric]

theorem an_actor_may_use_its_own_key (digits actor : List Char) (some : digits ≠ [])
    (numeric : ∀ c ∈ digits, c.isDigit = true) : keyAllowed actor (keyOf digits actor) = true := by
  simp [keyAllowed, ownKey, the_number_of_a_key_is_read_back digits actor numeric, some]

/-- No actor may use the post key of another author, whether a session or the controller. -/
theorem an_actor_cannot_take_the_key_of_another (digits actor author : List Char)
    (numeric : ∀ c ∈ digits, c.isDigit = true) (other : actor ≠ author) :
    keyAllowed actor (keyOf digits author) = false := by
  have reserved : reservedPrefix.isPrefixOf (keyOf digits author) = true := by
    simp [reservedPrefix, keyOf, keyPrefix, List.isPrefixOf]
  have differs : (keyOf digits author == keyOf digits actor) = false := by
    simp only [keyOf, beq_eq_false_iff_ne, ne_eq, List.append_cancel_left_eq, List.cons.injEq, true_and]
    exact fun same => other same.symm
  simp [keyAllowed, ownKey, reserved, the_number_of_a_key_is_read_back digits author numeric, differs]

theorem a_key_outside_the_reserved_prefix_is_allowed (actor key : List Char)
    (free : reservedPrefix.isPrefixOf key = false) : keyAllowed actor key = true := by
  simp [keyAllowed, free]

theorem a_reserved_key_of_another_shape_is_refused :
    keyAllowed "worker".toList "duty-anything".toList = false ∧
    keyAllowed "worker".toList "duty-occurrence--worker".toList = false ∧
    keyAllowed "a".toList "duty-occurrence-5-a-occurrence-1".toList = false := by decide

def dutyKey (number : Nat) (author : String) : String := String.ofList (keyOf (toString number).toList author.toList)

/-- Characters that are not shown and can reorder or hide what follows: Unicode format
characters and the line and paragraph separators, as inclusive code point ranges. -/
def hiddenRanges : List (Nat × Nat) := [
  (0x00AD, 0x00AD), (0x0600, 0x0605), (0x061C, 0x061C), (0x06DD, 0x06DD), (0x070F, 0x070F),
  (0x0890, 0x0891), (0x08E2, 0x08E2), (0x180E, 0x180E), (0x200B, 0x200F), (0x2028, 0x202E),
  (0x2060, 0x206F), (0xFEFF, 0xFEFF), (0xFFF9, 0xFFFB), (0x110BD, 0x110BD), (0x110CD, 0x110CD),
  (0x13430, 0x1343F), (0x1BCA0, 0x1BCA3), (0x1D173, 0x1D17A), (0xE0001, 0xE0001), (0xE0020, 0xE007F)]

def hidden (code : Nat) : Bool := hiddenRanges.any fun (low, high) => low ≤ code && code ≤ high

theorem separators_overrides_and_zero_width_space_are_hidden :
    hidden 0x2028 = true ∧ hidden 0x2029 = true ∧ hidden 0x202E = true ∧ hidden 0x200B = true := by decide

theorem ordinary_text_is_not_hidden : hidden 0x41 = false ∧ hidden 0x20 = false ∧ hidden 0xAC00 = false := by decide

def readable : String :=
  "An occurrence of a standing condition begins when the condition is seen at attention, or has stayed unknown longer than the time its reporter states. It ends when the condition has been reported fine for the settle time its reporter states, or is no longer reported. A passage through unknown or a shorter flap to fine does not end it. Its owner is the session named in the reporter's check file unless that session is unknown, gone or main, in which case it has none. The reporter tells the owner once per occurrence, tells main once when there is no owner, and tells nobody about an occurrence that was told or has ended. A reporter that stays silent longer than its stated time is one outage, whatever the number of its conditions, and the controller tells main once per outage. An outage ends once the reporter has reported again for its settle time. The board says beside an open occurrence whether an owner was told, main was told or nobody yet. Request keys beginning with duty- are reserved: an actor may use only the key of its own post, which ends in its own name.\n"

def rustBool (value : Bool) : String := if value then "true" else "false"

def rustSource : String :=
  "// Generated from workspace/duty/spec/Duty.lean.\n" ++
  "pub const RULES: &str = " ++ (Lean.Json.str readable).compress ++ ";\n" ++
  s!"pub const DEFAULT_UNKNOWN_SECONDS: u64 = {defaultUnknownSeconds};\n" ++
  s!"pub const MAXIMUM_UNKNOWN_SECONDS: u64 = {maximumUnknownSeconds};\n" ++
  s!"pub const DEFAULT_SETTLE_SECONDS: u64 = {defaultSettleSeconds};\n" ++
  s!"pub const MAXIMUM_SETTLE_SECONDS: u64 = {maximumSettleSeconds};\n" ++
  s!"pub const COUNT_DAYS: u64 = {countDays};\npub const KEPT_DAYS: u64 = {keptDays};\npub const KEPT_ROWS: u64 = {keptRows};\n\n" ++
  "#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub enum Seen {\n" ++
  String.join (seens.map fun s => "    " ++ s.name ++ ",\n") ++ "}\n\n" ++
  "#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub enum Cause {\n    Attention,\n    Unknown,\n}\n\n" ++
  "impl Cause {\n    pub fn name(self) -> &'static str {\n        match self {\n" ++
  "            Self::Attention => \"attention\",\n            Self::Unknown => \"unknown\",\n        }\n    }\n}\n\n" ++
  "#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub enum Change {\n    None,\n    Begin(Cause),\n    Finish,\n}\n\n" ++
  "#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub enum Telling {\n    Nothing,\n    Owner,\n    Main,\n}\n\n" ++
  "#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub enum Placement {\n    Owner,\n    Main,\n    Waiting,\n}\n\n" ++
  "pub fn valid_settle_seconds(seconds: u64) -> bool {\n    seconds <= MAXIMUM_SETTLE_SECONDS\n}\n\n" ++
  "/// Fine has settled once it has been reported for the stated time.\npub fn settling(age_seconds: u64, limit_seconds: u64) -> bool {\n    limit_seconds <= age_seconds\n}\n\n" ++
  "/// Whether the record keeps an ended occurrence of this age and rank among the newest.\npub fn kept(age_days: u64, rank: u64) -> bool {\n    age_days <= KEPT_DAYS && rank < KEPT_ROWS\n}\n\n" ++
  "pub fn valid_unknown_seconds(seconds: u64) -> bool {\n    (1..=MAXIMUM_UNKNOWN_SECONDS).contains(&seconds)\n}\n\n" ++
  "/// Unknown has lasted once it is older than the stated time.\npub fn lasting(age_seconds: u64, limit_seconds: u64) -> bool {\n    limit_seconds < age_seconds\n}\n\n" ++
  "/// What one sight of a condition does to its occurrence.\n#[rustfmt::skip]\npub fn change(active: bool, seen: Seen, lasted: bool, settled: bool) -> Change {\n" ++
  "    match (active, seen, lasted, settled) {\n" ++
  String.join (bools.flatMap fun a => seens.flatMap fun s => bools.flatMap fun l => bools.map fun d =>
    s!"        ({rustBool a}, Seen::{s.name}, {rustBool l}, {rustBool d}) => {(change a s l d).rust},\n") ++
  "    }\n}\n\n" ++
  "/// What the controller's sight of a reporter does to that reporter's outage.\n#[rustfmt::skip]\npub fn outage(active: bool, silent: bool, lasted: bool, settled: bool) -> Change {\n" ++
  "    match (active, silent, lasted, settled) {\n" ++
  String.join (bools.flatMap fun a => bools.flatMap fun s => bools.flatMap fun l => bools.map fun d =>
    s!"        ({rustBool a}, {rustBool s}, {rustBool l}, {rustBool d}) => {(outage a s l d).rust},\n") ++
  "    }\n}\n\n" ++
  "/// The key of the one post about an occurrence: its number, then its author.\npub fn duty_key(number: u64, author: &str) -> String {\n    format!(" ++
  (Lean.Json.str (String.ofList keyPrefix ++ "{number}-{author}")).compress ++ ")\n}\n\n" ++
  "/// Whether an actor may use a request key: any key outside the reserved prefix, and inside it\n/// only the key of its own post.\npub fn key_allowed(actor: &str, key: &str) -> bool {\n" ++
  "    if !key.starts_with(" ++ (Lean.Json.str (String.ofList reservedPrefix)).compress ++ ") {\n        return true;\n    }\n" ++
  "    key.strip_prefix(" ++ (Lean.Json.str (String.ofList keyPrefix)).compress ++ ").is_some_and(|rest| {\n" ++
  "        let digits = rest.chars().take_while(char::is_ascii_digit).count();\n" ++
  "        digits > 0 && rest[digits..].strip_prefix('-') == Some(actor)\n    })\n}\n\n" ++
  "/// Whether a character is not shown and can reorder or hide what follows.\n#[rustfmt::skip]\npub fn hidden(character: char) -> bool {\n    matches!(character as u32,\n" ++
  String.intercalate "\n" (hiddenRanges.map fun (low, high) => s!"        | {low}..={high}") ++ "\n    )\n}\n\n" ++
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
  "/// Where an open occurrence stands.\n#[rustfmt::skip]\npub fn placed(told: bool, to_main: bool) -> Placement {\n" ++
  "    match (told, to_main) {\n" ++
  String.join (bools.flatMap fun t => bools.map fun m =>
    s!"        ({rustBool t}, {rustBool m}) => Placement::{(placed t m).name},\n") ++
  "    }\n}\n\n" ++
  "/// What the board says beside an open occurrence; an owner's name follows the owner label.\n#[rustfmt::skip]\npub fn label(outage: bool, placement: Placement) -> &'static str {\n" ++
  "    match (outage, placement) {\n" ++
  String.join (bools.flatMap fun o => [Placement.owner, .main, .waiting].map fun p =>
    s!"        ({rustBool o}, Placement::{p.name}) => {(Lean.Json.str (label o p)).compress},\n") ++
  "    }\n}\n"

def tlaBool (value : Bool) := if value then "TRUE" else "FALSE"

def tlaSource : String :=
  "---- MODULE DutyRules ----\n" ++
  "Change(active, seen, lasted, settled) == CASE\n" ++
  String.intercalate "\n  [] " (bools.flatMap fun a => seens.flatMap fun s => bools.flatMap fun l => bools.map fun d =>
    "    active = " ++ tlaBool a ++ " /\\ seen = \"" ++ s.name.toLower ++ "\" /\\ lasted = " ++ tlaBool l ++
    " /\\ settled = " ++ tlaBool d ++ " -> \"" ++ (change a s l d).tla ++ "\"") ++ "\n" ++
  "Outage(active, silent, lasted, settled) == CASE\n" ++
  String.intercalate "\n  [] " (bools.flatMap fun a => bools.flatMap fun s => bools.flatMap fun l => bools.map fun d =>
    "    active = " ++ tlaBool a ++ " /\\ silent = " ++ tlaBool s ++ " /\\ lasted = " ++ tlaBool l ++
    " /\\ settled = " ++ tlaBool d ++ " -> \"" ++ (outage a s l d).tla ++ "\"") ++ "\n" ++
  "Tell(active, told, owned) == CASE\n" ++
  String.intercalate "\n  [] " (bools.flatMap fun a => bools.flatMap fun t => bools.map fun o =>
    "    active = " ++ tlaBool a ++ " /\\ told = " ++ tlaBool t ++ " /\\ owned = " ++ tlaBool o ++
    " -> \"" ++ (tell a t o).name.toLower ++ "\"") ++ "\n====\n"

end AcDuty
