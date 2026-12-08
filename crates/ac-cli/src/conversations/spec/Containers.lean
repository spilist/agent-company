namespace AcConversations

/-- What storing a snapshot does, given how its bytes relate to the container of its source. -/
inductive StoreAction where
  | known
  | refer
  | extend
  | byLength
  | open
  | apart
  deriving Repr, DecidableEq

/-- `recorded`: the digest already has a record. `present`: the source has a container.
`agrees`: the shorter of the container and the incoming bytes is a prefix of the longer. -/
def storeAction (recorded present : Bool) (stored incoming : Nat) (agrees : Bool) : StoreAction :=
  if recorded then .known
  else if !present then .open
  else if !agrees then .apart
  else if stored < incoming then .extend
  else if stored = incoming then .refer
  else .byLength

def agree (stored incoming : List UInt8) : Bool :=
  stored.take incoming.length == incoming.take stored.length

/-- An unreferenced file refers to a container only when the container already holds all of it. -/
def holds (stored incoming : Nat) (agrees : Bool) : Bool :=
  agrees && incoming ≤ stored

structure Record (D : Type) where
  digest : D
  container : Nat
  length : Nat

structure Store (D : Type) where
  containers : List (List UInt8) := []
  records : List (Record D) := []
  apart : List (Nat × Nat) := []

variable {D : Type} [DecidableEq D] (hash : List UInt8 → D)

def read (s : Store D) (r : Record D) : Option (List UInt8) :=
  match s.containers[r.container]? with
  | some bytes => if r.length ≤ bytes.length then some (bytes.take r.length) else none
  | none => none

/-- A record is readable when its length of its container exists and has its digest. -/
def Readable (s : Store D) (r : Record D) : Prop :=
  ∃ bytes, read s r = some bytes ∧ hash bytes = r.digest

def store (s : Store D) (target : Option Nat) (incoming : List UInt8) : Store D :=
  let held := target.bind fun t => s.containers[t]?
  let bytes := held.getD []
  let t := target.getD 0
  let fresh := s.containers.length
  let record (container : Nat) : Record D := ⟨hash incoming, container, incoming.length⟩
  match storeAction (s.records.any fun r => decide (r.digest = hash incoming)) held.isSome
      bytes.length incoming.length (agree bytes incoming) with
  | .known => s
  | .refer | .byLength => { s with records := record t :: s.records }
  | .extend =>
    { s with
      containers := s.containers.set t (bytes ++ incoming.drop bytes.length)
      records := record t :: s.records }
  | .open => { s with containers := s.containers ++ [incoming], records := record fresh :: s.records }
  | .apart =>
    { containers := s.containers ++ [incoming]
      records := record fresh :: s.records
      apart := (fresh, t) :: s.apart }

def storeAll (s : Store D) (imports : List (Option Nat × List UInt8)) : Store D :=
  imports.foldl (fun state item => store hash state item.1 item.2) s

theorem extend_facts {recorded present agrees : Bool} {stored incoming : Nat}
    (chosen : storeAction recorded present stored incoming agrees = .extend) :
    present = true ∧ agrees = true ∧ stored < incoming := by
  cases recorded <;> cases present <;> cases agrees <;>
    by_cases less : stored < incoming <;> by_cases same : stored = incoming <;>
    simp_all [storeAction]

theorem refer_facts {recorded present agrees : Bool} {stored incoming : Nat}
    (chosen : storeAction recorded present stored incoming agrees = .refer ∨
      storeAction recorded present stored incoming agrees = .byLength) :
    present = true ∧ agrees = true ∧ incoming ≤ stored := by
  cases recorded <;> cases present <;> cases agrees <;>
    by_cases less : stored < incoming <;> by_cases same : stored = incoming <;>
    simp_all [storeAction] <;> omega

theorem unrecorded_is_stored {present agrees : Bool} {stored incoming : Nat} :
    storeAction false present stored incoming agrees ≠ .known := by
  cases present <;> cases agrees <;>
    by_cases less : stored < incoming <;> by_cases same : stored = incoming <;>
    simp [storeAction, less, same]

omit [DecidableEq D] in
theorem held_target {s : Store D} {target : Option Nat}
    (present : (target.bind fun t => s.containers[t]?).isSome = true) :
    ∃ t bytes, target = some t ∧ s.containers[t]? = some bytes ∧
      (target.bind fun t => s.containers[t]?) = some bytes := by
  cases target with
  | none => simp at present
  | some t =>
    cases found : s.containers[t]? with
    | none => simp [found] at present
    | some bytes => exact ⟨t, bytes, rfl, found, by simp [found]⟩

theorem agreed_prefix {stored incoming : List UInt8} (agreed : agree stored incoming = true)
    (shorter : stored.length ≤ incoming.length) : incoming.take stored.length = stored := by
  have same : stored.take incoming.length = incoming.take stored.length := by
    simpa [agree] using agreed
  rw [← same]
  exact List.take_of_length_le shorter

theorem agree_symmetric (stored incoming : List UInt8) :
    agree stored incoming = agree incoming stored := by
  simp only [agree]
  exact Bool.eq_iff_iff.mpr ⟨fun h => by simpa using (by simpa using h : _ = _).symm,
    fun h => by simpa using (by simpa using h : _ = _).symm⟩

/-- An extension appends: the bytes a container held remain its prefix. -/
theorem continued_source_preserves_prefix (stored incoming : List UInt8) :
    (stored ++ incoming.drop stored.length).take stored.length = stored := by
  simp

theorem extended_container_is_the_source {stored incoming : List UInt8}
    (agreed : agree stored incoming = true) (shorter : stored.length ≤ incoming.length) :
    stored ++ incoming.drop stored.length = incoming := by
  have head := agreed_prefix agreed shorter
  calc stored ++ incoming.drop stored.length
      = incoming.take stored.length ++ incoming.drop stored.length := by rw [head]
    _ = incoming := List.take_append_drop _ _

/-- No action removes or changes a byte that a container already held. -/
theorem container_keeps_its_bytes (s : Store D) (target : Option Nat) (incoming : List UInt8)
    (index : Nat) (bytes : List UInt8) (held : s.containers[index]? = some bytes) :
    ∃ after, (store hash s target incoming).containers[index]? = some after ∧
      after.take bytes.length = bytes := by
  have inside : index < s.containers.length := (List.getElem?_eq_some_iff.mp held).1
  have appended : (s.containers ++ [incoming])[index]? = some bytes := by
    rw [List.getElem?_append_left inside]; exact held
  unfold store
  simp only []
  split
  · exact ⟨bytes, held, List.take_length⟩
  · exact ⟨bytes, held, List.take_length⟩
  · exact ⟨bytes, held, List.take_length⟩
  · next chosen =>
    obtain ⟨t, current, named, found, bound⟩ := held_target (extend_facts chosen).1
    simp only [bound]
    simp only [named, Option.getD_some]
    by_cases same : t = index
    · subst same
      have equal : current = bytes := Option.some.inj (found.symm.trans held)
      subst equal
      exact ⟨current ++ incoming.drop current.length, by simp [inside], by simp⟩
    · exact ⟨bytes, by simp [List.getElem?_set_ne same, held], List.take_length⟩
  · exact ⟨bytes, appended, List.take_length⟩
  · exact ⟨bytes, appended, List.take_length⟩

theorem read_is_kept (s : Store D) (target : Option Nat) (incoming : List UInt8)
    (r : Record D) (bytes : List UInt8) (readable : read s r = some bytes) :
    read (store hash s target incoming) r = some bytes := by
  unfold read at readable ⊢
  cases held : s.containers[r.container]? with
  | none => simp [held] at readable
  | some before =>
    simp only [held] at readable
    obtain ⟨after, found, kept⟩ := container_keeps_its_bytes hash s target incoming _ _ held
    simp only [found]
    by_cases fits : r.length ≤ before.length
    · simp only [fits, ite_true, Option.some.injEq] at readable
      have longer : before.length ≤ after.length := by
        have := congrArg List.length kept
        simp at this; omega
      have within : r.length ≤ after.length := Nat.le_trans fits longer
      simp only [within, ite_true, Option.some.injEq]
      rw [← readable, ← kept, List.take_take, Nat.min_eq_left fits]
    · simp [fits] at readable

theorem records_are_kept (s : Store D) (target : Option Nat) (incoming : List UInt8)
    (r : Record D) (recorded : r ∈ s.records) : r ∈ (store hash s target incoming).records := by
  unfold store
  simp only []
  split <;> simp [recorded]

/-- One store action leaves every readable record readable with the same bytes and digest. -/
theorem recorded_prefix_stays_readable (s : Store D) (target : Option Nat)
    (incoming : List UInt8) (r : Record D) (recorded : r ∈ s.records)
    (readable : Readable hash s r) :
    r ∈ (store hash s target incoming).records ∧ Readable hash (store hash s target incoming) r := by
  obtain ⟨bytes, found, digest⟩ := readable
  exact ⟨records_are_kept hash s target incoming r recorded,
    bytes, read_is_kept hash s target incoming r bytes found, digest⟩

/-- Every recorded prefix stays readable with its digest after any sequence of store actions. -/
theorem every_recorded_prefix_stays_readable (imports : List (Option Nat × List UInt8))
    (s : Store D) (r : Record D) (recorded : r ∈ s.records) (readable : Readable hash s r) :
    r ∈ (storeAll hash s imports).records ∧ Readable hash (storeAll hash s imports) r := by
  induction imports generalizing s with
  | nil => exact ⟨recorded, readable⟩
  | cons item rest step =>
    have next := recorded_prefix_stays_readable hash s item.1 item.2 r recorded readable
    exact step (store hash s item.1 item.2) next.1 next.2

/-- A snapshot not recorded before is recorded with exactly its own bytes, never a mixture. -/
theorem stored_snapshot_reads_back (s : Store D) (target : Option Nat) (incoming : List UInt8)
    (fresh : (s.records.any fun r => decide (r.digest = hash incoming)) = false) :
    ∃ r, r ∈ (store hash s target incoming).records ∧ r.digest = hash incoming ∧
      read (store hash s target incoming) r = some incoming := by
  unfold store
  simp only [fresh]
  split
  · next chosen => exact absurd chosen unrecorded_is_stored
  · next chosen =>
    have facts := refer_facts (.inl chosen)
    obtain ⟨t, current, named, found, bound⟩ := held_target facts.1
    simp only [bound, Option.getD_some] at facts
    have head := agreed_prefix ((agree_symmetric current incoming).symm.trans facts.2.1) facts.2.2
    exact ⟨_, List.mem_cons_self, rfl, by simp [read, named, found, facts.2.2, head]⟩
  · next chosen =>
    have facts := refer_facts (.inr chosen)
    obtain ⟨t, current, named, found, bound⟩ := held_target facts.1
    simp only [bound, Option.getD_some] at facts
    have head := agreed_prefix ((agree_symmetric current incoming).symm.trans facts.2.1) facts.2.2
    exact ⟨_, List.mem_cons_self, rfl, by simp [read, named, found, facts.2.2, head]⟩
  · next chosen =>
    have facts := extend_facts chosen
    obtain ⟨t, current, named, found, bound⟩ := held_target facts.1
    simp only [bound, Option.getD_some] at facts
    have inside : t < s.containers.length := (List.getElem?_eq_some_iff.mp found).1
    have whole := extended_container_is_the_source facts.2.1 (Nat.le_of_lt facts.2.2)
    simp only [bound]
    simp only [named, Option.getD_some, whole]
    exact ⟨_, List.mem_cons_self, rfl, by simp [read, inside]⟩
  · exact ⟨_, List.mem_cons_self, rfl, by simp [read]⟩
  · exact ⟨_, List.mem_cons_self, rfl, by simp [read]⟩

/-- Unrelated bytes are never refused and never appended: they open a container marked as
not continuing the earlier one, and the earlier container is unchanged. -/
theorem unrelated_source_opens_a_marked_container (s : Store D) (t : Nat)
    (stored incoming : List UInt8) (held : s.containers[t]? = some stored)
    (fresh : (s.records.any fun r => decide (r.digest = hash incoming)) = false)
    (unrelated : agree stored incoming = false) :
    (store hash s (some t) incoming).containers = s.containers ++ [incoming] ∧
      (s.containers.length, t) ∈ (store hash s (some t) incoming).apart := by
  simp [store, held, fresh, unrelated, storeAction]

/-- A first import of a source opens a container that is not marked. -/
theorem first_source_opens_an_unmarked_container (s : Store D) (incoming : List UInt8)
    (fresh : (s.records.any fun r => decide (r.digest = hash incoming)) = false) :
    (store hash s none incoming).containers = s.containers ++ [incoming] ∧
      (store hash s none incoming).apart = s.apart := by
  simp [store, fresh, storeAction]

/-- A source that grew is appended to its container, which then equals the source. -/
theorem complete_append_is_accepted (s : Store D) (t : Nat) (stored extra : List UInt8)
    (held : s.containers[t]? = some stored) (grew : extra ≠ [])
    (fresh : (s.records.any fun r => decide (r.digest = hash (stored ++ extra))) = false) :
    (store hash s (some t) (stored ++ extra)).containers = s.containers.set t (stored ++ extra) := by
  have longer : stored.length < stored.length + extra.length := by
    have : 0 < extra.length := List.length_pos_iff.mpr grew
    omega
  have whole : stored.take (stored.length + extra.length) = stored :=
    List.take_of_length_le (Nat.le_add_right _ _)
  simp [store, held, fresh, storeAction, agree, longer, whole]

/-- The action depends on the two lengths only through their order. -/
theorem action_depends_on_order (recorded present agrees : Bool) (a b c d : Nat)
    (less : a < b ↔ c < d) (same : a = b ↔ c = d) :
    storeAction recorded present a b agrees = storeAction recorded present c d agrees := by
  simp [storeAction, less, same]

/-- A container that holds an unreferenced file is referred to without writing a byte. -/
theorem held_file_writes_nothing (stored incoming : Nat) (agrees : Bool)
    (held : holds stored incoming agrees = true) :
    storeAction false true stored incoming agrees = .refer ∨
      storeAction false true stored incoming agrees = .byLength := by
  have facts : agrees = true ∧ incoming ≤ stored := by simpa [holds] using held
  by_cases same : stored = incoming
  · simp [storeAction, facts.1, same]
  · have : ¬ stored < incoming := by omega
    simp [storeAction, facts.1, same, this]

def StoreAction.rust : StoreAction → String
  | .known => "Known"
  | .refer => "Refer"
  | .extend => "Extend"
  | .byLength => "ByLength"
  | .open => "Open"
  | .apart => "Apart"

def StoreAction.tla (action : StoreAction) : String := action.rust.toLower

def orders : List (String × String × Nat × Nat) :=
  [("Less", "less", 0, 1), ("Equal", "equal", 1, 1), ("Greater", "greater", 1, 0)]

def flags : List Bool := [false, true]

def tlaBool (value : Bool) : String := if value then "TRUE" else "FALSE"

def containerRust : String :=
  "#[derive(Clone, Copy, Debug, PartialEq, Eq)]\npub enum StoreAction {\n" ++
  String.join ([StoreAction.known, .refer, .extend, .byLength, .open, .apart].map fun action =>
    s!"    {action.rust},\n") ++ "}\n\n" ++
  "pub fn store_action(\n    recorded: bool,\n    present: bool,\n    stored: u64,\n" ++
  "    incoming: u64,\n    agrees: bool,\n) -> StoreAction {\n" ++
  "    match (recorded, present, agrees, stored.cmp(&incoming)) {\n" ++
  String.join (flags.flatMap fun recorded => flags.flatMap fun present =>
    flags.flatMap fun agrees => orders.map fun (order, _, stored, incoming) =>
      s!"        ({recorded}, {present}, {agrees}, std::cmp::Ordering::{order}) => StoreAction::{(storeAction recorded present stored incoming agrees).rust},\n") ++
  "    }\n}\n\n" ++
  "pub fn holds(stored: u64, incoming: u64, agrees: bool) -> bool {\n" ++
  "    agrees && incoming <= stored\n}\n"

def containerTla : String :=
  "---- MODULE ContainersRules ----\n" ++
  "StoreAction(recorded, present, order, agrees) == CASE\n" ++
  String.intercalate "\n  [] " (flags.flatMap fun recorded => flags.flatMap fun present =>
    flags.flatMap fun agrees => orders.map fun (_, order, stored, incoming) =>
      "    recorded = " ++ tlaBool recorded ++ " /\\ present = " ++ tlaBool present ++
      " /\\ agrees = " ++ tlaBool agrees ++ " /\\ order = \"" ++ order ++ "\" -> \"" ++
      (storeAction recorded present stored incoming agrees).tla ++ "\"") ++
  "\n====\n"

end AcConversations
