import Lean

namespace AcSlots

/-- A machine keeps a fixed number of work slots. -/
def defaultSlots : Nat := 3
def maximumSlots : Nat := 16

def validCount (count : Nat) : Bool := 1 ≤ count && count ≤ maximumSlots

theorem a_count_is_valid_exactly_from_one_to_the_maximum (count : Nat) :
    validCount count = true ↔ 1 ≤ count ∧ count ≤ maximumSlots := by
  simp [validCount]

/-- What a free slot may keep between claims, in megabytes; above it the ignored files go. -/
def defaultMegabytes : Nat := 3072

def overgrown (megabytes limit : Nat) : Bool := limit < megabytes

theorem a_slot_drops_its_caches_exactly_when_over_its_limit (megabytes limit : Nat) :
    overgrown megabytes limit = true ↔ limit < megabytes := by
  simp [overgrown]

inductive Action where
  | claim | release
  deriving DecidableEq, Repr

def actions : List Action := [.claim, .release]

def Action.name : Action → String
  | .claim => "Claim" | .release => "Release"

/-- Whether a slot is held after `action`, or `none` when the action is refused.
`token` says that the request carries the token of the slot's current claim. -/
def step (held token : Bool) : Action → Option Bool
  | .claim => if held then none else some true
  | .release => if held && token then some false else none

theorem a_claim_takes_exactly_a_free_slot (held token next : Bool) :
    step held token .claim = some next ↔ held = false ∧ next = true := by
  cases held <;> cases next <;> simp [step]

theorem a_release_frees_exactly_the_slot_whose_token_it_carries (held token next : Bool) :
    step held token .release = some next ↔ held = true ∧ token = true ∧ next = false := by
  cases held <;> cases token <;> cases next <;> simp [step]

/-- Releasing drops what the slot holds, so work that exists nowhere else needs an explicit discard:
uncommitted changes, or commits that no branch or other reference reaches. -/
def releasable (uncommitted unreferenced discard : Bool) : Bool := discard || (!uncommitted && !unreferenced)

theorem a_release_drops_work_exactly_with_a_discard (uncommitted unreferenced discard : Bool) :
    releasable uncommitted unreferenced discard = true ↔
      discard = true ∨ (uncommitted = false ∧ unreferenced = false) := by
  cases uncommitted <;> cases unreferenced <;> cases discard <;> simp [releasable]

/-- The position of the slot to claim: the first that is not held. -/
def choose (held : List Bool) : Option Nat := held.findIdx? (!·)

theorem the_chosen_slot_is_exactly_the_first_free_one (held : List Bool) (index : Nat) :
    choose held = some index ↔
      ∃ bound : index < held.length, step held[index] false .claim = some true ∧
        ∀ earlier (before : earlier < index), held[earlier] = true := by
  simp [choose, step, List.findIdx?_eq_some_iff_getElem]

theorem nothing_is_chosen_exactly_when_every_slot_is_held (held : List Bool) :
    choose held = none ↔ ∀ slot ∈ held, slot = true := by
  simp [choose]

def readable : String :=
  "A machine keeps a fixed number of work slots. Each slot is one Git worktree and one scratch folder, reused by one claim after another. A claim takes the first free slot and lasts until it is released; a held slot is never taken. When every slot is held the request is refused and names the holders. A claim returns a token; releasing requires the token of the slot's current claim, so an earlier holder changes nothing after its slot has been claimed again. A release refuses to drop uncommitted changes or commits that no reference reaches unless it is told to discard them. A released slot that has grown past its size limit drops the files Git ignores.\n"

def rustBool (value : Bool) : String := if value then "true" else "false"

def combinations : List (Bool × Bool × Bool) :=
  [false, true].flatMap fun a => [false, true].flatMap fun b => [false, true].map fun c => (a, b, c)

def pairs : List (Bool × Bool) := [false, true].flatMap fun a => [false, true].map fun b => (a, b)

def rustSource : String :=
  "// Generated from slots/spec/Slots.lean.\n" ++
  "pub const RULES: &str = " ++ (Lean.Json.str readable).compress ++ ";\n" ++
  s!"pub const DEFAULT_SLOTS: u64 = {defaultSlots};\npub const MAXIMUM_SLOTS: u64 = {maximumSlots};\n" ++
  s!"pub const DEFAULT_MEGABYTES: u64 = {defaultMegabytes};\n\n" ++
  "#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub enum Action {\n" ++
  String.join (actions.map fun a => "    " ++ a.name ++ ",\n") ++ "}\n\n" ++
  "pub fn valid_count(count: u64) -> bool {\n    (1..=MAXIMUM_SLOTS).contains(&count)\n}\n\n" ++
  "pub fn overgrown(megabytes: u64, limit: u64) -> bool {\n    limit < megabytes\n}\n\n" ++
  "#[rustfmt::skip]\npub fn releasable(uncommitted: bool, unreferenced: bool, discard: bool) -> bool {\n" ++
  "    match (uncommitted, unreferenced, discard) {\n" ++
  String.join (combinations.map fun (u, r, d) =>
    s!"        ({rustBool u}, {rustBool r}, {rustBool d}) => {rustBool (releasable u r d)},\n") ++
  "    }\n}\n\n" ++
  "#[rustfmt::skip]\npub fn step(held: bool, token: bool, action: Action) -> Option<bool> {\n" ++
  "    match (held, token, action) {\n" ++
  String.join (pairs.flatMap fun (h, t) => actions.filterMap fun a =>
    (step h t a).map fun next =>
      s!"        ({rustBool h}, {rustBool t}, Action::{a.name}) => Some({rustBool next}),\n") ++
  "        _ => None,\n    }\n}\n\n" ++
  "pub fn choose(held: &[bool]) -> Option<usize> {\n    held.iter().position(|held| !held)\n}\n"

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
