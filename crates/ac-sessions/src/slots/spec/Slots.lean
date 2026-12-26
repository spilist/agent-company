import Lean

namespace AcSlots

/-- A machine keeps a fixed number of work slots. -/
def defaultSlots : Nat := 3
def maximumSlots : Nat := 16

def validCount (count : Nat) : Bool := 1 ≤ count && count ≤ maximumSlots

theorem a_count_is_valid_exactly_from_one_to_the_maximum (count : Nat) :
    validCount count = true ↔ 1 ≤ count ∧ count ≤ maximumSlots := by simp [validCount]

/-- Above this size in whole MiB, release starts trimming ignored output. -/
def defaultMegabytes : Nat := 8192

def overgrown (megabytes limit : Nat) : Bool := limit < megabytes

theorem a_slot_trims_exactly_when_over_its_limit (megabytes limit : Nat) :
    overgrown megabytes limit = true ↔ limit < megabytes := by simp [overgrown]

/-- Only a successful first clean and a complete measurement supply a remaining size. -/
def clearRemainder (remaining : Option Nat) (limit : Nat) : Bool :=
  match remaining with
  | none => true
  | some n => overgrown n limit

theorem keep_only_a_known_remainder_within_budget (remaining : Option Nat) (limit : Nat) :
    clearRemainder remaining limit = false ↔ ∃ n, remaining = some n ∧ n ≤ limit := by
  cases remaining <;> simp [clearRemainder, overgrown]

inductive Action where
  | claim | release
  deriving DecidableEq, Repr

def actions : List Action := [.claim, .release]

def Action.name : Action → String
  | .claim => "Claim" | .release => "Release"

/-- Whether a slot is held after `action`, or `none` when the action is refused.
`token` says that the request carries the token of the slot's current claim. -/
def step (held token : Bool) (action : Action) : Option Bool :=
  match action with
  | .claim => if held then none else some true
  | .release => if held && token then some false else none

theorem a_claim_takes_exactly_a_free_slot (held token next : Bool) :
    step held token .claim = some next ↔ held = false ∧ next = true := by simp [AcSlots.step]

theorem a_release_frees_exactly_the_slot_whose_token_it_carries (held token next : Bool) :
    step held token .release = some next ↔ held = true ∧ token = true ∧ next = false := by grind [AcSlots.step]

/-- Releasing drops what the slot holds, so work that exists nowhere else needs an explicit discard:
uncommitted changes, or commits that no branch or other reference reaches. -/
def releasable (uncommitted unreferenced discard : Bool) : Bool := discard || (!uncommitted && !unreferenced)

theorem a_release_drops_work_exactly_with_a_discard (uncommitted unreferenced discard : Bool) :
    releasable uncommitted unreferenced discard = true ↔
      discard = true ∨ (uncommitted = false ∧ unreferenced = false) := by simp [AcSlots.releasable]

/-- The position of the slot to claim: the first that is not held. -/
def choose (held : List Bool) : Option Nat := held.findIdx? (!·)

/-- The board and a claim use the same mask before any preparation attempt. -/
def vacancies (held : List Bool) : Nat := (held.filter (!·)).length

theorem no_choice_iff_no_vacancy (held : List Bool) :
    choose held = none ↔ vacancies held = 0 := by simp [AcSlots.choose, AcSlots.vacancies]

/-- Annotate a candidate when this CLI has no opening or cannot read the inventory. -/
def vacancyNote (free : Option Nat) : String :=
  if free.isNone then " (local capacity unknown)"
  else if free == some 0 then " withheld: no empty slot for this CLI"
  else ""

theorem an_unqualified_candidate_has_a_slot (held : List Bool) :
    vacancyNote (some (vacancies held)) = "" ↔ choose held ≠ none := by
  simp [vacancyNote, no_choice_iff_no_vacancy]

theorem the_chosen_slot_is_exactly_the_first_free_one (held : List Bool) (index : Nat) :
    choose held = some index ↔
      ∃ bound : index < held.length, step held[index] false .claim = some true ∧
        ∀ earlier (before : earlier < index), held[earlier] = true := by simp [choose, step, List.findIdx?_eq_some_iff_getElem]

/-- Marking the chosen slot leaves one candidate fewer, so a claim tries each slot at most once. -/
theorem a_failed_slot_leaves_one_candidate_fewer (mask : List Bool) (index : Nat)
    (chosen : choose mask = some index) :
    (mask.set index true).count false + 1 = mask.count false := by grind [AcSlots.choose, AcSlots.step, AcSlots.a_claim_takes_exactly_a_free_slot, AcSlots.the_chosen_slot_is_exactly_the_first_free_one]

/-- Trust is granted only by recorded consent for this machine and agent. A pre-existing entry is never owned by ac, and revocation removes only an entry ac previously added. -/
def trustAdd (consented present : Bool) : Bool := consented && !present
def trustRemove (consented owned unchanged : Bool) : Bool := !consented && owned && unchanged

theorem trust_never_added_without_consent (present : Bool) :
    trustAdd false present = false := by simp [trustAdd]

theorem trust_removal_requires_ownership_and_unchanged_entry (consented owned unchanged : Bool) :
    trustRemove consented owned unchanged = true ↔
      consented = false ∧ owned = true ∧ unchanged = true := by
  cases consented <;> cases owned <;> cases unchanged <;> decide

def readable : String :=
  "A machine keeps a fixed number of work slots. Each slot is one Git worktree and one scratch folder, reused by one claim after another. A claim takes the first free slot that it can prepare and lasts until it is released; a free slot it cannot prepare stays free for the next claim to try again, and a held slot is never taken. When every slot is held the request is refused and names the holders. A claim returns a token; releasing requires the token of the slot's current claim, so an earlier holder changes nothing after its slot has been claimed again. A release refuses to drop uncommitted changes or commits that no reference reaches unless it is told to discard them.\n\nRelease trims ignored files only when the visible size in whole MiB exceeds the slot limit. An incomplete first scan warns and gives a lower bound. If that bound exceeds the limit, release asks Git to clear all ignored files directly. If a complete scan shows an excess, Git first tries to remove ignored files under target/ at the worktree root. Release skips the full clean only if that succeeds and a complete second scan fits the limit.\n"

def pairs : List (Bool × Bool) := [false, true].flatMap fun a => [false, true].map fun b => (a, b)

def tlaBool (value : Bool) := if value then "TRUE" else "FALSE"

def tlaSource : String :=
  "---- MODULE SlotsRules ----\n" ++
  "Step(held, token, action) == CASE\n" ++
  String.intercalate "\n  [] " (pairs.flatMap fun (h, t) => actions.filterMap fun a =>
    (step h t a).map fun next =>
      "    held = " ++ tlaBool h ++ " /\\ token = " ++ tlaBool t ++
      " /\\ action = \"" ++ a.name.toLower ++ "\" -> \"" ++ (if next then "held" else "free") ++ "\"") ++
  "\n  [] OTHER -> \"rejected\"\n====\n"

end AcSlots
