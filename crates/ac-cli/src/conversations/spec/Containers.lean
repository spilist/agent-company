namespace AcConversations

/-- What storing a snapshot does, given how its bytes relate to the container of its source. -/
inductive StoreAction where
  | known
  | refer
  | extend
  | byLength
  | open
  | apart
  | damaged
  deriving Repr, DecidableEq

/-- What the container file holds past the length this database recorded, compared with the
incoming bytes there: a shorter file, nothing, the same bytes, or other bytes. -/
inductive Past where
  | missing
  | nothing
  | agreeing
  | differing
  deriving Repr, DecidableEq

def pastOf (available stored : Nat) (tailAgrees : Bool) : Past :=
  if available < stored then .missing
  else if available = stored then .nothing
  else if tailAgrees then .agreeing
  else .differing

/-- `recorded`: the digest already has a record. `present`: the source has a container.
`agrees`: the shorter of the recorded bytes and the incoming bytes is a prefix of the longer. -/
def storeAction (recorded present : Bool) (stored incoming : Nat) (agrees : Bool)
    (past : Past) : StoreAction :=
  if recorded then .known
  else if !present then .open
  else if past = .missing then .damaged
  else if !agrees then .apart
  else if stored < incoming then (if past = .differing then .apart else .extend)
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

/-- `files` is what is on disk; `records` and `apart` belong to one database, which may be
older than the files beside it. -/
structure Store (D : Type) where
  files : List (List UInt8) := []
  records : List (Record D) := []
  apart : List (Nat × Nat) := []

variable {D : Type} [DecidableEq D] (hash : List UInt8 → D)

def read (s : Store D) (r : Record D) : Option (List UInt8) :=
  match s.files[r.container]? with
  | some bytes => if r.length ≤ bytes.length then some (bytes.take r.length) else none
  | none => none

/-- A record is readable when that length of its container file exists and has its digest. -/
def Readable (s : Store D) (r : Record D) : Prop :=
  ∃ bytes, read s r = some bytes ∧ hash bytes = r.digest

def found (s : Store D) (target : Option (Nat × Nat)) : Option (Nat × Nat × List UInt8) :=
  target.bind fun t => (s.files[t.1]?).map fun file => (t.1, t.2, file)

/-- `target` names the container of the source and the length the database recorded for it. -/
def store (s : Store D) (target : Option (Nat × Nat)) (incoming : List UInt8) : Store D :=
  let fresh := s.files.length
  let record (container : Nat) : Record D := ⟨hash incoming, container, incoming.length⟩
  let recorded := s.records.any fun r => decide (r.digest = hash incoming)
  let opened : Store D :=
    { s with files := s.files ++ [incoming], records := record fresh :: s.records }
  match found s target with
  | none =>
    match storeAction recorded false 0 incoming.length false .nothing with
    | .open => opened
    | _ => s
  | some (t, stored, file) =>
    match storeAction recorded true stored incoming.length (agree (file.take stored) incoming)
        (pastOf file.length stored (agree (file.drop stored) (incoming.drop stored))) with
    | .known | .damaged | .open => s
    | .refer | .byLength => { s with records := record t :: s.records }
    | .extend =>
      { s with
        files := s.files.set t (file ++ incoming.drop file.length)
        records := record t :: s.records }
    | .apart => { opened with apart := (fresh, t) :: s.apart }

def storeAll (s : Store D) (imports : List (Option (Nat × Nat) × List UInt8)) : Store D :=
  imports.foldl (fun state item => store hash state item.1 item.2) s

theorem extend_facts {recorded agrees : Bool} {stored incoming : Nat} {past : Past}
    (chosen : storeAction recorded true stored incoming agrees past = .extend) :
    agrees = true ∧ stored < incoming ∧ (past = .nothing ∨ past = .agreeing) := by
  cases recorded <;> cases agrees <;> cases past <;>
    by_cases less : stored < incoming <;> by_cases same : stored = incoming <;>
    simp_all [storeAction]

theorem refer_facts {recorded agrees : Bool} {stored incoming : Nat} {past : Past}
    (chosen : storeAction recorded true stored incoming agrees past = .refer ∨
      storeAction recorded true stored incoming agrees past = .byLength) :
    agrees = true ∧ incoming ≤ stored ∧ past ≠ .missing := by
  cases recorded <;> cases agrees <;> cases past <;>
    by_cases less : stored < incoming <;> by_cases same : stored = incoming <;>
    simp_all [storeAction] <;> omega

theorem unrecorded_is_decided {present agrees : Bool} {stored incoming : Nat} {past : Past} :
    storeAction false present stored incoming agrees past ≠ .known := by
  cases present <;> cases agrees <;> cases past <;>
    by_cases less : stored < incoming <;> by_cases same : stored = incoming <;>
    simp [storeAction, less, same]

theorem present_never_opens {recorded agrees : Bool} {stored incoming : Nat} {past : Past} :
    storeAction recorded true stored incoming agrees past ≠ .open := by
  cases recorded <;> cases agrees <;> cases past <;>
    by_cases less : stored < incoming <;> by_cases same : stored = incoming <;>
    simp [storeAction, less, same]

theorem damaged_is_missing {recorded present agrees : Bool} {stored incoming : Nat} {past : Past}
    (chosen : storeAction recorded present stored incoming agrees past = .damaged) :
    past = .missing := by
  cases recorded <;> cases present <;> cases agrees <;> cases past <;>
    by_cases less : stored < incoming <;> by_cases same : stored = incoming <;>
    simp_all [storeAction]

theorem past_facts (available stored : Nat) (tailAgrees : Bool) :
    (pastOf available stored tailAgrees = .missing ↔ available < stored) ∧
      (pastOf available stored tailAgrees = .nothing → available = stored) ∧
      (pastOf available stored tailAgrees = .agreeing → stored < available ∧ tailAgrees = true) := by
  cases tailAgrees <;> by_cases less : available < stored <;>
    by_cases same : available = stored <;> simp [pastOf, less, same] <;> omega

omit [DecidableEq D] in
theorem found_file {s : Store D} {target : Option (Nat × Nat)} {t stored : Nat}
    {file : List UInt8} (located : found s target = some (t, stored, file)) :
    s.files[t]? = some file ∧ target = some (t, stored) := by
  cases target with
  | none => simp [found] at located
  | some pair =>
    cases held : s.files[pair.1]? with
    | none => simp [found, held] at located
    | some bytes =>
      simp [found, held] at located
      obtain ⟨first, second, third⟩ := located
      subst first second third
      exact ⟨held, rfl⟩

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

/-- Recorded bytes and the bytes past them that both agree with a source make a file that agrees. -/
theorem agreeing_tail_joins {file incoming : List UInt8} {stored : Nat}
    (head : agree (file.take stored) incoming = true)
    (tail : agree (file.drop stored) (incoming.drop stored) = true)
    (within : stored ≤ file.length) (shorter : stored ≤ incoming.length) :
    agree file incoming = true := by
  have start : incoming.take stored = file.take stored := by
    have := agreed_prefix head (by simp [Nat.min_eq_left within]; exact shorter)
    simpa [Nat.min_eq_left within] using this
  have rest : (file.drop stored).take (incoming.length - stored) =
      (incoming.drop stored).take (file.length - stored) := by
    simpa [agree] using tail
  have whole (list : List UInt8) (count : Nat) (inside : stored ≤ count) :
      list.take count = list.take stored ++ (list.drop stored).take (count - stored) := by
    rw [← List.take_append_drop stored (list.take count), List.take_take, List.drop_take,
      Nat.min_eq_left inside]
  by_cases longer : stored ≤ incoming.length ∧ stored ≤ file.length
  · simp only [agree, beq_iff_eq]
    rw [whole file incoming.length longer.1, whole incoming file.length longer.2, start, rest]
  · omega

theorem extended_container_is_the_source {stored incoming : List UInt8}
    (agreed : agree stored incoming = true) (shorter : stored.length ≤ incoming.length) :
    stored ++ incoming.drop stored.length = incoming := by
  have head := agreed_prefix agreed shorter
  calc stored ++ incoming.drop stored.length
      = incoming.take stored.length ++ incoming.drop stored.length := by rw [head]
    _ = incoming := List.take_append_drop _ _

/-- Appending only what a file does not hold yet leaves the source as the file's prefix. -/
theorem adopted_tail_reads_the_source {file incoming : List UInt8}
    (agreed : agree file incoming = true) :
    (file ++ incoming.drop file.length).take incoming.length = incoming := by
  by_cases shorter : file.length ≤ incoming.length
  · rw [extended_container_is_the_source agreed shorter]; simp
  · have longer : incoming.length ≤ file.length := by omega
    rw [List.drop_of_length_le longer, List.append_nil]
    exact agreed_prefix ((agree_symmetric file incoming).symm.trans agreed) longer

/-- An extension appends: the bytes a file held remain its prefix. -/
theorem continued_source_preserves_prefix (file incoming : List UInt8) :
    (file ++ incoming.drop file.length).take file.length = file := by
  simp

/-- No action removes or changes a byte that any container file holds, whatever the database
says about that file, so a database restored beside newer files cannot damage them. -/
theorem container_keeps_its_bytes (s : Store D) (target : Option (Nat × Nat))
    (incoming : List UInt8) (index : Nat) (bytes : List UInt8)
    (held : s.files[index]? = some bytes) :
    ∃ after, (store hash s target incoming).files[index]? = some after ∧
      after.take bytes.length = bytes := by
  have inside : index < s.files.length := (List.getElem?_eq_some_iff.mp held).1
  have appended : (s.files ++ [incoming])[index]? = some bytes := by
    rw [List.getElem?_append_left inside]; exact held
  unfold store
  simp only []
  split
  · split
    · exact ⟨bytes, appended, List.take_length⟩
    · exact ⟨bytes, held, List.take_length⟩
  · next t stored file located =>
    have current := (found_file located).1
    split
    · exact ⟨bytes, held, List.take_length⟩
    · exact ⟨bytes, held, List.take_length⟩
    · exact ⟨bytes, held, List.take_length⟩
    · exact ⟨bytes, held, List.take_length⟩
    · exact ⟨bytes, held, List.take_length⟩
    · by_cases same : t = index
      · subst same
        have equal : file = bytes := Option.some.inj (current.symm.trans held)
        subst equal
        exact ⟨file ++ incoming.drop file.length, by simp [inside], by simp⟩
      · exact ⟨bytes, by simp [List.getElem?_set_ne same, held], List.take_length⟩
    · exact ⟨bytes, appended, List.take_length⟩

theorem read_is_kept (s : Store D) (target : Option (Nat × Nat)) (incoming : List UInt8)
    (r : Record D) (bytes : List UInt8) (readable : read s r = some bytes) :
    read (store hash s target incoming) r = some bytes := by
  unfold read at readable ⊢
  cases held : s.files[r.container]? with
  | none => simp [held] at readable
  | some before =>
    simp only [held] at readable
    obtain ⟨after, located, kept⟩ := container_keeps_its_bytes hash s target incoming _ _ held
    simp only [located]
    by_cases fits : r.length ≤ before.length
    · simp only [fits, ite_true, Option.some.injEq] at readable
      have longer : before.length ≤ after.length := by
        have := congrArg List.length kept
        simp at this; omega
      have within : r.length ≤ after.length := Nat.le_trans fits longer
      simp only [within, ite_true, Option.some.injEq]
      rw [← readable, ← kept, List.take_take, Nat.min_eq_left fits]
    · simp [fits] at readable

theorem records_are_kept (s : Store D) (target : Option (Nat × Nat)) (incoming : List UInt8)
    (r : Record D) (recorded : r ∈ s.records) : r ∈ (store hash s target incoming).records := by
  unfold store
  simp only []
  split <;> split <;> simp [recorded]

/-- One store action leaves every readable record readable with the same bytes and digest,
whether this database holds the record or another database beside the same files does. -/
theorem recorded_prefix_stays_readable (s : Store D) (target : Option (Nat × Nat))
    (incoming : List UInt8) (r : Record D) (readable : Readable hash s r) :
    Readable hash (store hash s target incoming) r := by
  obtain ⟨bytes, located, digest⟩ := readable
  exact ⟨bytes, read_is_kept hash s target incoming r bytes located, digest⟩

/-- Every recorded prefix stays readable with its digest after any sequence of store actions
with any targets and recorded lengths, including those of an older database. -/
theorem every_recorded_prefix_stays_readable (imports : List (Option (Nat × Nat) × List UInt8))
    (s : Store D) (r : Record D) (readable : Readable hash s r) :
    Readable hash (storeAll hash s imports) r := by
  induction imports generalizing s with
  | nil => exact readable
  | cons item rest step =>
    exact step (store hash s item.1 item.2)
      (recorded_prefix_stays_readable hash s item.1 item.2 r readable)

theorem every_record_stays_recorded (imports : List (Option (Nat × Nat) × List UInt8))
    (s : Store D) (r : Record D) (recorded : r ∈ s.records) :
    r ∈ (storeAll hash s imports).records := by
  induction imports generalizing s with
  | nil => exact recorded
  | cons item rest step =>
    exact step (store hash s item.1 item.2) (records_are_kept hash s item.1 item.2 r recorded)

/-- A snapshot not recorded before is recorded with exactly its own bytes, never a mixture,
unless the container file is shorter than its record, which stores nothing. -/
theorem stored_snapshot_reads_back (s : Store D) (target : Option (Nat × Nat))
    (incoming : List UInt8)
    (fresh : (s.records.any fun r => decide (r.digest = hash incoming)) = false)
    (whole : ∀ t stored file, found s target = some (t, stored, file) → stored ≤ file.length) :
    ∃ r, r ∈ (store hash s target incoming).records ∧ r.digest = hash incoming ∧
      read (store hash s target incoming) r = some incoming := by
  unfold store
  simp only [fresh]
  split
  · simp [storeAction, read]
  · next t stored file located =>
    have current := (found_file located).1
    have within := whole t stored file located
    have inside : t < s.files.length := (List.getElem?_eq_some_iff.mp current).1
    split
    · next chosen => exact absurd chosen unrecorded_is_decided
    · next chosen =>
      have missing := damaged_is_missing chosen
      have := (past_facts file.length stored _).1.mp missing
      omega
    · next chosen => exact absurd chosen present_never_opens
    · next chosen =>
      have facts := refer_facts (.inl chosen)
      have fits : incoming.length ≤ (file.take stored).length := by
        simp [Nat.min_eq_left within]; exact facts.2.1
      have head := agreed_prefix ((agree_symmetric _ incoming).symm.trans facts.1) fits
      rw [List.take_take, Nat.min_eq_left facts.2.1] at head
      exact ⟨_, List.mem_cons_self, rfl,
        by simp [read, current, Nat.le_trans facts.2.1 within, head]⟩
    · next chosen =>
      have facts := refer_facts (.inr chosen)
      have fits : incoming.length ≤ (file.take stored).length := by
        simp [Nat.min_eq_left within]; exact facts.2.1
      have head := agreed_prefix ((agree_symmetric _ incoming).symm.trans facts.1) fits
      rw [List.take_take, Nat.min_eq_left facts.2.1] at head
      exact ⟨_, List.mem_cons_self, rfl,
        by simp [read, current, Nat.le_trans facts.2.1 within, head]⟩
    · next chosen =>
      have facts := extend_facts chosen
      have agreed : agree file incoming = true := by
        rcases facts.2.2 with nothing | agreeing
        · have same := (past_facts file.length stored _).2.1 nothing
          have : file.take stored = file := List.take_of_length_le (by omega)
          rw [this] at facts; exact facts.1
        · have tail := ((past_facts file.length stored _).2.2 agreeing).2
          exact agreeing_tail_joins facts.1 tail within (Nat.le_of_lt facts.2.1)
      have back := adopted_tail_reads_the_source agreed
      have long : incoming.length ≤ (file ++ incoming.drop file.length).length := by
        simp; omega
      refine ⟨_, List.mem_cons_self, rfl, ?_⟩
      simp only [read, List.getElem?_set_self inside]
      simp only [long, ite_true, back]
    · exact ⟨_, List.mem_cons_self, rfl, by simp [read]⟩

/-- Unrelated bytes are never refused and never appended: they open a container marked as
not continuing the earlier one, and the earlier file is unchanged. -/
theorem unrelated_source_opens_a_marked_container (s : Store D) (t stored : Nat)
    (file incoming : List UInt8) (held : s.files[t]? = some file) (within : stored ≤ file.length)
    (fresh : (s.records.any fun r => decide (r.digest = hash incoming)) = false)
    (unrelated : agree (file.take stored) incoming = false) :
    (store hash s (some (t, stored)) incoming).files = s.files ++ [incoming] ∧
      (s.files.length, t) ∈ (store hash s (some (t, stored)) incoming).apart := by
  have present : pastOf file.length stored
      (agree (file.drop stored) (incoming.drop stored)) ≠ .missing := by
    intro missing
    have := (past_facts file.length stored _).1.mp missing
    omega
  simp [store, found, held, fresh, unrelated, storeAction, present]

/-- A source that continues what this database recorded, beside a file that already holds
other bytes past that length, is stored apart; the file and those bytes are left alone. -/
theorem differing_tail_is_stored_apart (s : Store D) (t stored : Nat)
    (file incoming : List UInt8) (held : s.files[t]? = some file) (longer : stored < file.length)
    (grew : stored < incoming.length)
    (fresh : (s.records.any fun r => decide (r.digest = hash incoming)) = false)
    (continues : agree (file.take stored) incoming = true)
    (differs : agree (file.drop stored) (incoming.drop stored) = false) :
    (store hash s (some (t, stored)) incoming).files = s.files ++ [incoming] ∧
      (s.files.length, t) ∈ (store hash s (some (t, stored)) incoming).apart := by
  have past : pastOf file.length stored false = .differing := by
    have : ¬ file.length < stored := by omega
    have : ¬ file.length = stored := by omega
    simp [pastOf, *]
  simp [store, found, held, fresh, continues, differs, storeAction, past, grew]

/-- A first import of a source opens a container that is not marked. -/
theorem first_source_opens_an_unmarked_container (s : Store D) (incoming : List UInt8)
    (fresh : (s.records.any fun r => decide (r.digest = hash incoming)) = false) :
    (store hash s none incoming).files = s.files ++ [incoming] ∧
      (store hash s none incoming).apart = s.apart := by
  simp [store, found, fresh, storeAction]

/-- A source that grew is appended to its container file, which then equals the source. -/
theorem complete_append_is_accepted (s : Store D) (t : Nat) (stored extra : List UInt8)
    (held : s.files[t]? = some stored) (grew : extra ≠ [])
    (fresh : (s.records.any fun r => decide (r.digest = hash (stored ++ extra))) = false) :
    (store hash s (some (t, stored.length)) (stored ++ extra)).files =
      s.files.set t (stored ++ extra) := by
  have longer : stored.length < stored.length + extra.length := by
    have : 0 < extra.length := List.length_pos_iff.mpr grew
    omega
  have whole : stored.take (stored.length + extra.length) = stored :=
    List.take_of_length_le (Nat.le_add_right _ _)
  simp [store, found, held, fresh, storeAction, agree, longer, whole, pastOf]

/-- The action depends on the two lengths only through their order. -/
theorem action_depends_on_order (recorded present agrees : Bool) (past : Past) (a b c d : Nat)
    (less : a < b ↔ c < d) (same : a = b ↔ c = d) :
    storeAction recorded present a b agrees past = storeAction recorded present c d agrees past := by
  simp [storeAction, less, same]

theorem past_depends_on_order (tailAgrees : Bool) (a b c d : Nat)
    (less : a < b ↔ c < d) (same : a = b ↔ c = d) :
    pastOf a b tailAgrees = pastOf c d tailAgrees := by
  simp [pastOf, less, same]

theorem holds_depends_on_order (agrees : Bool) (a b c d : Nat) (same : b ≤ a ↔ d ≤ c) :
    holds a b agrees = holds c d agrees := by
  simp [holds, same]

/-- A container that holds an unreferenced file is referred to without writing a byte. -/
theorem held_file_writes_nothing (stored incoming : Nat) (agrees : Bool) (past : Past)
    (held : holds stored incoming agrees = true) (present : past ≠ .missing) :
    storeAction false true stored incoming agrees past = .refer ∨
      storeAction false true stored incoming agrees past = .byLength := by
  have facts : agrees = true ∧ incoming ≤ stored := by simpa [holds] using held
  by_cases same : stored = incoming
  · simp [storeAction, facts.1, same, present]
  · have : ¬ stored < incoming := by omega
    simp [storeAction, facts.1, same, this, present]

/-- The length to rebuild a damaged container to: the longest of its snapshots' original files
that still verifies. Each original is given as its length and whether it verifies. -/
def rebuildFrom : List (Nat × Bool) → Option Nat
  | [] => none
  | (length, verifies) :: rest =>
    if verifies then
      match rebuildFrom rest with
      | none => some length
      | some best => some (max length best)
    else rebuildFrom rest

theorem rebuild_uses_a_verifying_original (originals : List (Nat × Bool)) (chosen : Nat)
    (found : rebuildFrom originals = some chosen) : (chosen, true) ∈ originals := by
  induction originals generalizing chosen with
  | nil => simp [rebuildFrom] at found
  | cons original rest step =>
    obtain ⟨length, verifies⟩ := original
    cases verifies with
    | false => exact List.mem_cons_of_mem _ (step chosen (by simpa [rebuildFrom] using found))
    | true =>
      cases best : rebuildFrom rest with
      | none =>
        have : length = chosen := by simpa [rebuildFrom, best] using found
        subst this; exact List.mem_cons_self
      | some other =>
        have same : max length other = chosen := by simpa [rebuildFrom, best] using found
        by_cases longer : other ≤ length
        · have : length = chosen := by rw [← same]; exact (Nat.max_eq_left longer).symm
          subst this; exact List.mem_cons_self
        · have : other = chosen := by rw [← same]; exact (Nat.max_eq_right (by omega)).symm
          subst this; exact List.mem_cons_of_mem _ (step other best)

theorem rebuild_uses_the_longest_verifying_original (originals : List (Nat × Bool))
    (length : Nat) (verifying : (length, true) ∈ originals) :
    ∃ chosen, rebuildFrom originals = some chosen ∧ length ≤ chosen := by
  induction originals with
  | nil => simp at verifying
  | cons original rest step =>
    obtain ⟨first, verifies⟩ := original
    rcases List.mem_cons.mp verifying with here | later
    · have same : first = length ∧ verifies = true := by
        have := Prod.mk.inj here; exact ⟨this.1.symm, this.2.symm⟩
      obtain ⟨rfl, rfl⟩ := same
      cases best : rebuildFrom rest with
      | none => exact ⟨first, by simp [rebuildFrom, best], Nat.le_refl _⟩
      | some other => exact ⟨max first other, by simp [rebuildFrom, best], Nat.le_max_left _ _⟩
    · obtain ⟨chosen, found, bound⟩ := step later
      cases verifies with
      | false => exact ⟨chosen, by simpa [rebuildFrom] using found, bound⟩
      | true =>
        exact ⟨max first chosen, by simp [rebuildFrom, found],
          Nat.le_trans bound (Nat.le_max_right _ _)⟩

def StoreAction.rust : StoreAction → String
  | .known => "Known"
  | .refer => "Refer"
  | .extend => "Extend"
  | .byLength => "ByLength"
  | .open => "Open"
  | .apart => "Apart"
  | .damaged => "Damaged"

def StoreAction.tla (action : StoreAction) : String := action.rust.toLower

def Past.rust : Past → String
  | .missing => "Missing"
  | .nothing => "Nothing"
  | .agreeing => "Agreeing"
  | .differing => "Differing"

def pasts : List Past := [.missing, .nothing, .agreeing, .differing]

/-- One pair of lengths for each order of a first and a second length. -/
def orders : List (String × String × Nat × Nat) :=
  [("Less", "less", 0, 1), ("Equal", "equal", 1, 1), ("Greater", "greater", 1, 0)]

def flags : List Bool := [false, true]

def tlaBool (value : Bool) : String := if value then "TRUE" else "FALSE"

def containerRust : String :=
  "#[derive(Clone, Copy, Debug, PartialEq, Eq)]\npub enum StoreAction {\n" ++
  String.join ([StoreAction.known, .refer, .extend, .byLength, .open, .apart, .damaged].map
    fun action => s!"    {action.rust},\n") ++ "}\n\n" ++
  "#[derive(Clone, Copy, Debug, PartialEq, Eq)]\npub enum Past {\n" ++
  String.join (pasts.map fun past => s!"    {past.rust},\n") ++ "}\n\n" ++
  "pub fn store_action(\n    recorded: bool,\n    present: bool,\n    stored: u64,\n" ++
  "    incoming: u64,\n    agrees: bool,\n    past: Past,\n) -> StoreAction {\n" ++
  "    use std::cmp::Ordering::{Equal, Greater, Less};\n" ++
  "    match (recorded, present, agrees, stored.cmp(&incoming), past) {\n" ++
  String.join (flags.flatMap fun recorded => flags.flatMap fun present =>
    flags.flatMap fun agrees => orders.flatMap fun (order, _, stored, incoming) =>
      pasts.map fun past =>
        s!"        ({recorded}, {present}, {agrees}, {order}, Past::{past.rust}) => StoreAction::{(storeAction recorded present stored incoming agrees past).rust},\n") ++
  "    }\n}\n\n" ++
  "pub fn past_of(available: u64, stored: u64, tail_agrees: bool) -> Past {\n" ++
  "    use std::cmp::Ordering::{Equal, Greater, Less};\n" ++
  "    match (available.cmp(&stored), tail_agrees) {\n" ++
  String.join (orders.flatMap fun (order, _, available, stored) => flags.map fun tail =>
    s!"        ({order}, {tail}) => Past::{(pastOf available stored tail).rust},\n") ++
  "    }\n}\n\n" ++
  "pub fn holds(stored: u64, incoming: u64, agrees: bool) -> bool {\n" ++
  "    use std::cmp::Ordering::{Equal, Greater, Less};\n" ++
  "    match (stored.cmp(&incoming), agrees) {\n" ++
  String.join (orders.flatMap fun (order, _, stored, incoming) => flags.map fun agrees =>
    s!"        ({order}, {agrees}) => {holds stored incoming agrees},\n") ++
  "    }\n}\n\n" ++
  "pub fn rebuild_from(originals: &[(u64, bool)]) -> Option<u64> {\n" ++
  "    originals\n        .iter()\n        .filter(|original| original.1)\n" ++
  "        .map(|original| original.0)\n        .max()\n}\n"

def containerTla : String :=
  "---- MODULE ContainersRules ----\n" ++
  "StoreAction(recorded, present, order, agrees, past) == CASE\n" ++
  String.intercalate "\n  [] " (flags.flatMap fun recorded => flags.flatMap fun present =>
    flags.flatMap fun agrees => orders.flatMap fun (_, order, stored, incoming) =>
      pasts.map fun past =>
        "    recorded = " ++ tlaBool recorded ++ " /\\ present = " ++ tlaBool present ++
        " /\\ agrees = " ++ tlaBool agrees ++ " /\\ order = \"" ++ order ++
        "\" /\\ past = \"" ++ past.rust.toLower ++ "\" -> \"" ++
        (storeAction recorded present stored incoming agrees past).tla ++ "\"") ++
  "\nPastOf(order, tailAgrees) == CASE\n" ++
  String.intercalate "\n  [] " (orders.flatMap fun (_, order, available, stored) =>
    flags.map fun tail =>
      "    order = \"" ++ order ++ "\" /\\ tailAgrees = " ++ tlaBool tail ++ " -> \"" ++
      (pastOf available stored tail).rust.toLower ++ "\"") ++
  "\n====\n"

end AcConversations
