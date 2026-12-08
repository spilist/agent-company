import Lean

namespace AcSlots

/-- A machine keeps a fixed number of work slots; each claim lasts a bounded number of hours. -/
def defaultSlots : Nat := 3
def maximumSlots : Nat := 16
def defaultHours : Nat := 2
def maximumHours : Nat := 24

/-- What a free slot may keep between claims, in megabytes; above it the ignored files go. -/
def defaultMegabytes : Nat := 3072

def overgrown (megabytes limit : Nat) : Bool := limit < megabytes

theorem a_slot_within_its_limit_keeps_its_caches (megabytes limit : Nat) (within : megabytes ≤ limit) :
    overgrown megabytes limit = false := by
  simp [overgrown]; omega

theorem a_slot_over_its_limit_drops_its_caches (megabytes limit : Nat) (over : limit < megabytes) :
    overgrown megabytes limit = true := by
  simp [overgrown]; omega

def validCount (count : Nat) : Bool := 1 ≤ count && count ≤ maximumSlots
def validHours (hours : Nat) : Bool := 1 ≤ hours && hours ≤ maximumHours

inductive Action where
  | claim | renew | release
  deriving DecidableEq, Repr

def actions : List Action := [.claim, .renew, .release]

def Action.name : Action → String
  | .claim => "Claim" | .renew => "Renew" | .release => "Release"

/-- A claim has lapsed once the clock has passed its deadline. -/
def lapsed (deadline now : Nat) : Bool := deadline < now

/-- Whether a slot is held after `action`, or `none` when the action is refused.
`token` says that the request carries the token of the slot's current claim. -/
def step (held lapsed token : Bool) : Action → Option Bool
  | .claim => if !held || lapsed then some true else none
  | .renew => if held && token then some true else none
  | .release => if held && token then some false else none

theorem a_running_claim_is_never_taken (token : Bool) : step true false token .claim = none := by
  cases token <;> rfl

theorem a_free_slot_can_be_claimed (lapsed token : Bool) : step false lapsed token .claim = some true := by
  cases lapsed <;> cases token <;> rfl

theorem a_lapsed_claim_can_be_taken (token : Bool) : step true true token .claim = some true := by
  cases token <;> rfl

theorem an_earlier_token_changes_nothing (held lapsed : Bool) (action : Action) (other : action ≠ .claim) :
    step held lapsed false action = none := by
  cases action <;> cases held <;> cases lapsed <;> simp_all [step]

theorem a_free_slot_accepts_no_token (lapsed token : Bool) (action : Action) (other : action ≠ .claim) :
    step false lapsed token action = none := by
  cases action <;> cases lapsed <;> cases token <;> simp_all [step]

theorem the_holder_can_always_release (lapsed : Bool) : step true lapsed true .release = some false := by
  cases lapsed <;> rfl

theorem the_holder_can_renew_until_someone_else_claims (lapsed : Bool) :
    step true lapsed true .renew = some true := by
  cases lapsed <;> rfl

/-- Renewing gives the claim `span` from now, and never an earlier deadline than it had. -/
def renewed (deadline now span : Nat) : Nat := max deadline (now + span)

theorem renewing_never_shortens_a_claim (deadline now span : Nat) : deadline ≤ renewed deadline now span := by
  simp [renewed]; omega

theorem a_renewed_claim_lasts_the_span (deadline now span : Nat) : now + span ≤ renewed deadline now span := by
  simp [renewed]; omega

theorem the_clock_never_revives_a_lapsed_claim (deadline now later : Nat)
    (gone : lapsed deadline now = true) (order : now ≤ later) : lapsed deadline later = true := by
  simp [lapsed] at *
  omega

/-- Releasing drops what the slot holds, so work that exists nowhere else needs an explicit discard:
uncommitted changes, or commits that no branch or other reference reaches. -/
def releasable (uncommitted unreferenced discard : Bool) : Bool := discard || (!uncommitted && !unreferenced)

theorem a_release_drops_no_work_without_a_discard (uncommitted unreferenced : Bool)
    (allowed : releasable uncommitted unreferenced false = true) :
    uncommitted = false ∧ unreferenced = false := by
  cases uncommitted <;> cases unreferenced <;> simp_all [releasable]

theorem a_clean_slot_releases_without_a_discard : releasable false false false = true := by rfl

/-- Preference among slots: a free slot before a lapsed one, and within each the slot whose
worktree already belongs to the requested repository. `none` means the slot cannot be claimed. -/
def rank (held lapsed same : Bool) : Option Nat :=
  match held, lapsed, same with
  | false, _, true => some 0
  | false, _, false => some 1
  | true, true, true => some 2
  | true, true, false => some 3
  | true, false, _ => none

theorem rank_agrees_with_claim (held lapsed same token : Bool) :
    (rank held lapsed same).isSome = (step held lapsed token .claim).isSome := by
  cases held <;> cases lapsed <;> cases same <;> cases token <;> rfl

def ranks : List Nat := [0, 1, 2, 3]

theorem every_rank_is_listed (held lapsed same : Bool) (r : Nat) (h : rank held lapsed same = some r) :
    r ∈ ranks := by
  cases held <;> cases lapsed <;> cases same <;> simp_all [rank, ranks]

/-- The earliest slot of exactly this rank. -/
def first (r : Nat) (slots : List (Bool × Bool × Bool)) : Option Nat :=
  slots.findIdx? fun (held, lapsed, same) => rank held lapsed same == some r

/-- The position of the slot to claim: the best rank, and the earliest slot among equals. -/
def choose (slots : List (Bool × Bool × Bool)) : Option Nat := ranks.findSome? (first · slots)

/-- The chosen slot is the earliest of its rank, and no slot has a better rank. -/
theorem no_better_or_earlier_slot_is_passed_over (slots : List (Bool × Bool × Bool)) (index : Nat)
    (chosen : choose slots = some index) :
    ∃ r, first r slots = some index ∧ ∀ better, better < r → first better slots = none := by
  simp only [choose, ranks, List.findSome?] at chosen
  split at chosen
  · exact ⟨0, by simp_all, by omega⟩
  · split at chosen
    · refine ⟨1, by simp_all, fun better less => ?_⟩
      have : better = 0 := by omega
      simp_all
    · split at chosen
      · refine ⟨2, by simp_all, fun better less => ?_⟩
        have : better = 0 ∨ better = 1 := by omega
        rcases this with h | h <;> simp_all
      · split at chosen
        · refine ⟨3, by simp_all, fun better less => ?_⟩
          have : better = 0 ∨ better = 1 ∨ better = 2 := by omega
          rcases this with h | h | h <;> simp_all
        · simp at chosen

theorem nothing_is_chosen_from_no_slots : choose [] = none := by rfl
theorem running_claims_leave_nothing_to_choose :
    choose [(true, false, true), (true, false, false), (true, false, true)] = none := by decide
theorem a_free_slot_is_chosen_before_a_lapsed_one :
    choose [(true, true, true), (false, false, false)] = some 1 := by decide
theorem a_slot_already_on_the_repository_is_preferred :
    choose [(false, false, false), (false, false, true)] = some 1 := by decide
theorem equal_slots_are_taken_in_order :
    choose [(true, false, false), (false, false, true), (false, false, true)] = some 1 := by decide

def combinations : List (Bool × Bool × Bool) :=
  [false, true].flatMap fun a => [false, true].flatMap fun b => [false, true].map fun c => (a, b, c)

theorem the_chosen_slot_can_be_claimed (slots : List (Bool × Bool × Bool)) (index : Nat)
    (chosen : choose slots = some index) :
    ∃ held lapsed same, slots[index]? = some (held, lapsed, same) ∧ (rank held lapsed same).isSome := by
  obtain ⟨r, _, found⟩ := List.exists_of_findSome?_eq_some chosen
  obtain ⟨bound, holds, _⟩ := List.findIdx?_eq_some_iff_getElem.mp found
  refine ⟨slots[index].1, slots[index].2.1, slots[index].2.2, by simp [bound], ?_⟩
  simp_all

theorem nothing_chosen_means_nothing_can_be_claimed (slots : List (Bool × Bool × Bool))
    (nothing : choose slots = none) (slot : Bool × Bool × Bool) (member : slot ∈ slots) :
    rank slot.1 slot.2.1 slot.2.2 = none := by
  cases value : rank slot.1 slot.2.1 slot.2.2 with
  | none => rfl
  | some r =>
    have listed := every_rank_is_listed _ _ _ r value
    have absent := (List.findSome?_eq_none_iff.mp nothing) r listed
    have each := List.findIdx?_eq_none_iff.mp absent slot member
    simp_all

def readable : String :=
  "A machine keeps a fixed number of work slots. Each slot is one Git worktree and one scratch folder, reused by one claim after another. A claim takes a free slot, or a slot whose claim has passed its deadline, preferring a free slot and then a slot whose worktree already belongs to the requested repository. A claim that has not passed its deadline is never taken. A claim returns a token; renewing and releasing require the token of the slot's current claim, so an earlier holder changes nothing after its slot has been claimed again. The holder may renew or release a lapsed claim until someone else claims the slot; renewing never shortens a claim. When every slot is held by a running claim the request is refused and names the holders. A release refuses to drop uncommitted changes or commits that no reference reaches unless it is told to discard them. A released slot that has grown past its size limit drops the files Git ignores. Claiming a lapsed slot first saves its uncommitted changes as one patch and points one reference at its commits. The claim is recorded before the slot is emptied, so an earlier holder's token stops working before its content changes.\n"

def rustBool (value : Bool) : String := if value then "true" else "false"

def rustSource : String :=
  "// Generated from slots/spec/Slots.lean.\n" ++
  "pub const RULES: &str = " ++ (Lean.Json.str readable).compress ++ ";\n" ++
  s!"pub const DEFAULT_SLOTS: u64 = {defaultSlots};\npub const MAXIMUM_SLOTS: u64 = {maximumSlots};\n" ++
  s!"pub const DEFAULT_HOURS: u64 = {defaultHours};\npub const MAXIMUM_HOURS: u64 = {maximumHours};\n\n" ++
  "#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub enum Action {\n" ++
  String.join (actions.map fun a => "    " ++ a.name ++ ",\n") ++ "}\n\n" ++
  "pub fn valid_count(count: u64) -> bool {\n    (1..=MAXIMUM_SLOTS).contains(&count)\n}\n\n" ++
  s!"pub const DEFAULT_MEGABYTES: u64 = {defaultMegabytes};\n\n" ++
  "/// Whether a released slot has outgrown what it may keep.\npub fn overgrown(megabytes: u64, limit: u64) -> bool {\n    limit < megabytes\n}\n\n" ++
  "pub fn valid_hours(hours: u64) -> bool {\n    (1..=MAXIMUM_HOURS).contains(&hours)\n}\n\n" ++
  "/// A claim has lapsed once the clock has passed its deadline.\npub fn lapsed(deadline: u64, now: u64) -> bool {\n    deadline < now\n}\n\n" ++
  "/// The deadline after renewing: the span from now, and never earlier than before.\npub fn renewed(deadline: u64, now: u64, span: u64) -> u64 {\n    deadline.max(now + span)\n}\n\n" ++
  "/// Whether a release may drop what the slot holds.\n#[rustfmt::skip]\npub fn releasable(uncommitted: bool, unreferenced: bool, discard: bool) -> bool {\n" ++
  "    match (uncommitted, unreferenced, discard) {\n" ++
  String.join (combinations.map fun (u, r, d) =>
    s!"        ({rustBool u}, {rustBool r}, {rustBool d}) => {rustBool (releasable u r d)},\n") ++
  "    }\n}\n\n" ++
  "/// Whether a slot is held after the action; `None` refuses it.\n#[rustfmt::skip]\npub fn step(held: bool, lapsed: bool, token: bool, action: Action) -> Option<bool> {\n" ++
  "    match (held, lapsed, token, action) {\n" ++
  String.join (combinations.flatMap fun (h, l, t) => actions.filterMap fun a =>
    (step h l t a).map fun next =>
      s!"        ({rustBool h}, {rustBool l}, {rustBool t}, Action::{a.name}) => Some({rustBool next}),\n") ++
  "        _ => None,\n    }\n}\n\n" ++
  "/// Preference among slots, lowest first; `None` cannot be claimed.\n#[rustfmt::skip]\npub fn rank(held: bool, lapsed: bool, same: bool) -> Option<u8> {\n" ++
  "    match (held, lapsed, same) {\n" ++
  String.join (combinations.filterMap fun (h, l, s) =>
    (rank h l s).map fun r => s!"        ({rustBool h}, {rustBool l}, {rustBool s}) => Some({r}),\n") ++
  "        _ => None,\n    }\n}\n\n" ++
  "/// The position of the slot to claim: the best rank, and the earliest slot among equals.\n" ++
  "pub fn choose(slots: &[(bool, bool, bool)]) -> Option<usize> {\n" ++
  "    slots\n        .iter()\n        .enumerate()\n" ++
  "        .filter_map(|(index, &(held, lapsed, same))| Some((rank(held, lapsed, same)?, index)))\n" ++
  "        .min()\n        .map(|(_, index)| index)\n}\n"

def tlaBool (value : Bool) := if value then "TRUE" else "FALSE"

/-- Every deadline and clock value the bounded model reaches. -/
def modelTimes : List Nat := List.range 9
def modelLease : Nat := 2

def tlaSource : String :=
  "---- MODULE SlotsRules ----\n" ++
  "Lapsed(deadline, now) == <<deadline, now>> \\in {" ++
  String.intercalate ", " (modelTimes.flatMap fun d => modelTimes.filterMap fun n =>
    if lapsed d n then some s!"<<{d}, {n}>>" else none) ++ "}\n" ++
  s!"Lease == {modelLease}\n" ++
  "Renewed(deadline, now) == CASE\n" ++
  String.intercalate "\n  [] " (modelTimes.flatMap fun d => modelTimes.map fun n =>
    s!"    deadline = {d} /\\ now = {n} -> {renewed d n modelLease}") ++ "\n" ++
  "Step(held, lapsed, token, action) == CASE\n" ++
  String.intercalate "\n  [] " (combinations.flatMap fun (h, l, t) => actions.filterMap fun a =>
    (step h l t a).map fun next =>
      "    held = " ++ tlaBool h ++ " /\\ lapsed = " ++ tlaBool l ++ " /\\ token = " ++ tlaBool t ++
      " /\\ action = \"" ++ a.name.toLower ++ "\" -> \"" ++ (if next then "held" else "free") ++ "\"") ++
  "\n  [] OTHER -> \"rejected\"\n====\n"

end AcSlots
