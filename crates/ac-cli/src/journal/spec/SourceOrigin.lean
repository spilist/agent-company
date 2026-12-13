import Lean
import Translate

namespace AcSourceOrigin

-- Inputs are already validated, identity-bound observations; native role is not one.
inductive Origin where
  | unknown | human | internal | conflict
  deriving Repr, DecidableEq

def classify (human internal : Bool) : Origin :=
  if human then (if internal then .conflict else .human)
  else if internal then .internal else .unknown

def permitsHumanSource (human internal : Bool) : Bool :=
  classify human internal == .human

theorem unknown_is_not_human : permitsHumanSource false false = false := by decide
theorem internal_is_not_human : permitsHumanSource false true = false := by decide
theorem contradictory_is_not_human : permitsHumanSource true true = false := by decide
theorem positive_uncontradicted_human_is_eligible : permitsHumanSource true false = true := by decide
theorem internal_observation_fences_human (human : Bool) :
    permitsHumanSource human true = false := by cases human <;> decide

-- Who an archived user event is attributed to. A person's statement needs the provider's record of
-- a person, no provider mark and no named delivery; everything this model cannot settle is unknown.
inductive Sender where
  | unknown | person | sentByAc | automated
  deriving Repr, DecidableEq

-- What the delivery table records about an identity a row names, relative to the row's session.
inductive Standing where
  | unrecorded | claimed | foreign | uncertain
  deriving Repr, DecidableEq

/-- What the delivery table records about an identity a row names. -/
def standing (tableRead recorded sameSession : Bool) : Standing :=
  if !tableRead then .uncertain
  else if !recorded then .unrecorded
  else if !sameSession then .foreign
  else .claimed

inductive Claim where
  | none | sent | doubtful
  deriving Repr, DecidableEq

def mentionClaim (state : Standing) (seen : Bool) : Claim :=
  match state with
  | .unrecorded => .none
  | .claimed => if seen then .doubtful else .sent
  | .foreign | .uncertain => .doubtful

def merge : Claim → Claim → Claim
  | .doubtful, _ | _, .doubtful => .doubtful
  | .sent, _ | _, .sent => .sent
  | .none, .none => .none

def marked (automated metaRow summary sidechain headless : Bool) : Bool :=
  automated || metaRow || summary || sidechain || headless

def senderOf (person mark : Bool) (claim : Claim) : Sender :=
  match classify person (mark || !(claim == .none)) with
  | .human => .person
  | .unknown => .unknown
  | .internal => if mark then .automated else if claim == .sent then .sentByAc else .unknown
  | .conflict => if !mark && claim == .sent then .sentByAc else .unknown

-- A marked row is settled by its marks, so it does not use up a delivery.
def counts (mark : Bool) (state : Standing) : Bool :=
  !mark && state == .claimed

structure Mention where
  delivery : String
  standing : Standing

-- A row carries nothing about whether its branch was continued after a rewind.
structure Row where
  person : Bool
  marked : Bool
  mentions : List Mention

def rowClaim (seen : List String) (mentions : List Mention) : Claim :=
  mentions.foldl (fun claim m => merge claim (mentionClaim m.standing (seen.contains m.delivery))) .none

def Row.sender (seen : List String) (row : Row) : Sender :=
  senderOf row.person row.marked (rowClaim seen row.mentions)

def Row.counted (row : Row) : List String :=
  (row.mentions.filter fun m => counts row.marked m.standing).map (·.delivery)

/-- Attributes rows in archive order; a delivery counts for the first unmarked row naming it. -/
def attributeAll : List String → List Row → List Sender
  | _, [] => []
  | seen, row :: rest => row.sender seen :: attributeAll (row.counted ++ seen) rest

theorem person_needs_a_recorded_person_and_nothing_else (person marked : Bool) (claim : Claim) :
    senderOf person marked claim = .person ↔ (person = true ∧ marked = false ∧ claim = .none) := by
  cases person <;> cases marked <;> cases claim <;> decide

theorem person_agrees_with_the_source_rule (person marked : Bool) (claim : Claim) :
    senderOf person marked claim = .person ↔
      permitsHumanSource person (marked || !(claim == .none)) = true := by
  cases person <;> cases marked <;> cases claim <;> decide

theorem a_row_without_marks_is_unknown : senderOf false false .none = .unknown := by decide

theorem unknown_is_never_upgraded_to_person (marked : Bool) (claim : Claim) :
    senderOf false marked claim ≠ .person := by
  cases marked <;> cases claim <;> decide

theorem a_named_delivery_is_never_a_person (person marked : Bool) (claim : Claim)
    (named : claim ≠ .none) : senderOf person marked claim ≠ .person := by
  cases person <;> cases marked <;> cases claim <;> first | decide | exact absurd rfl named

theorem a_doubtful_delivery_is_never_sent_or_a_person (person marked : Bool) :
    senderOf person marked .doubtful ≠ .sentByAc ∧ senderOf person marked .doubtful ≠ .person := by
  cases person <;> cases marked <;> decide

theorem a_provider_mark_is_never_sent_or_a_person (person : Bool) (claim : Claim) :
    senderOf person true claim ≠ .sentByAc ∧ senderOf person true claim ≠ .person := by
  cases person <;> cases claim <;> decide

theorem claimed_needs_a_recorded_delivery_of_the_same_session
    (tableRead recorded sameSession : Bool) :
    standing tableRead recorded sameSession = .claimed ↔
      tableRead = true ∧ recorded = true ∧ sameSession = true := by
  cases tableRead <;> cases recorded <;> cases sameSession <;> decide

theorem a_foreign_uncertain_or_repeated_mention_is_doubtful (standing : Standing) (seen : Bool)
    (h : standing = .foreign ∨ standing = .uncertain ∨ (standing = .claimed ∧ seen = true)) :
    mentionClaim standing seen = .doubtful := by
  cases standing <;> cases seen <;> first | rfl | (exfalso; revert h; decide)

theorem merge_keeps_doubt_left (claim : Claim) : merge .doubtful claim = .doubtful := by
  cases claim <;> rfl

theorem merge_keeps_doubt_right (claim : Claim) : merge claim .doubtful = .doubtful := by
  cases claim <;> rfl

theorem doubt_survives_later_mentions (seen : List String) (mentions : List Mention) :
    mentions.foldl (fun claim m => merge claim (mentionClaim m.standing (seen.contains m.delivery)))
      .doubtful = .doubtful := by
  induction mentions with
  | nil => rfl
  | cons m rest ih => simpa [List.foldl, merge_keeps_doubt_left] using ih

theorem one_doubtful_mention_makes_the_row_doubtful (seen : List String) (mentions : List Mention)
    (m : Mention) (present : m ∈ mentions)
    (doubt : mentionClaim m.standing (seen.contains m.delivery) = .doubtful) :
    rowClaim seen mentions = .doubtful := by
  unfold rowClaim
  suffices general : ∀ start : Claim,
      mentions.foldl (fun claim m => merge claim (mentionClaim m.standing (seen.contains m.delivery)))
        start = .doubtful from general .none
  induction mentions with
  | nil => cases present
  | cons first rest ih =>
    intro start
    rcases List.mem_cons.mp present with same | later
    · subst same
      simp only [List.foldl, doubt, merge_keeps_doubt_right]
      exact doubt_survives_later_mentions seen rest
    · simp only [List.foldl]
      exact ih later _

-- A row naming a delivery that an earlier row already used is unknown or automated, whatever else
-- it names.
theorem a_delivery_already_counted_is_never_sent_or_a_person (seen : List String) (row : Row)
    (m : Mention) (present : m ∈ row.mentions) (claimed : m.standing = .claimed)
    (used : m.delivery ∈ seen) :
    row.sender seen ≠ .sentByAc ∧ row.sender seen ≠ .person := by
  have doubt : rowClaim seen row.mentions = .doubtful :=
    one_doubtful_mention_makes_the_row_doubtful seen row.mentions m present (by
      simp [mentionClaim, claimed, used])
  unfold Row.sender
  rw [doubt]
  exact a_doubtful_delivery_is_never_sent_or_a_person row.person row.marked

theorem a_counted_delivery_stays_counted (seen : List String) (row : Row) (delivery : String)
    (used : delivery ∈ seen) : delivery ∈ row.counted ++ seen :=
  List.mem_append.mpr (Or.inr used)

-- At most one row per delivery: once a delivery is counted, no later row naming it is sent by ac
-- or a person's.
theorem a_delivery_counts_for_one_row (rows : List Row) :
    ∀ (seen : List String) (delivery : String), delivery ∈ seen →
      ∀ pair ∈ rows.zip (attributeAll seen rows),
        (∃ m ∈ pair.1.mentions, m.standing = .claimed ∧ m.delivery = delivery) →
        pair.2 ≠ .sentByAc ∧ pair.2 ≠ .person := by
  induction rows with
  | nil => intro _ _ _ pair present; cases present
  | cons row rest ih =>
    intro seen delivery used pair present named
    simp only [attributeAll, List.zip_cons_cons] at present
    rcases List.mem_cons.mp present with here | later
    · subst here
      obtain ⟨m, inRow, claimed, same⟩ := named
      exact a_delivery_already_counted_is_never_sent_or_a_person seen row m inRow claimed
        (same ▸ used)
    · exact ih (row.counted ++ seen) delivery
        (a_counted_delivery_stays_counted seen row delivery used) pair later named

theorem the_first_row_counts_its_claimed_delivery (row : Row) (m : Mention)
    (unmarked : row.marked = false) (present : m ∈ row.mentions) (claimed : m.standing = .claimed) :
    m.delivery ∈ row.counted := by
  unfold Row.counted
  exact List.mem_map.mpr ⟨m, List.mem_filter.mpr ⟨present, by rw [counts, unmarked, claimed]; decide⟩, rfl⟩

theorem sent_by_ac_needs_an_unmarked_row_and_a_sent_claim (person marked : Bool) (claim : Claim) :
    senderOf person marked claim = .sentByAc ↔ (marked = false ∧ claim = .sent) := by
  cases person <;> cases marked <;> cases claim <;> decide

theorem automated_needs_a_mark_and_no_recorded_person (person marked : Bool) (claim : Claim) :
    senderOf person marked claim = .automated ↔ (person = false ∧ marked = true) := by
  cases person <;> cases marked <;> cases claim <;> decide

theorem a_marked_row_recording_a_person_is_unknown (claim : Claim) :
    senderOf true true claim = .unknown := by
  cases claim <;> decide

theorem no_readable_table_is_uncertain (recorded sameSession : Bool) :
    standing false recorded sameSession = .uncertain := rfl

theorem only_an_unrecorded_mention_claims_nothing (standing : Standing) (seen : Bool) :
    mentionClaim standing seen = .none ↔ standing = .unrecorded := by
  cases standing <;> cases seen <;> decide

theorem merge_is_none_only_for_two_nones (left right : Claim) :
    merge left right = .none ↔ (left = .none ∧ right = .none) := by
  cases left <;> cases right <;> decide

theorem a_row_claims_nothing_only_when_every_mention_is_unrecorded (seen : List String)
    (mentions : List Mention) :
    rowClaim seen mentions = .none ↔ ∀ m ∈ mentions, m.standing = .unrecorded := by
  unfold rowClaim
  suffices general : ∀ start : Claim,
      mentions.foldl (fun claim m => merge claim (mentionClaim m.standing (seen.contains m.delivery)))
        start = .none ↔ (start = .none ∧ ∀ m ∈ mentions, m.standing = .unrecorded) by
    simpa using general .none
  induction mentions with
  | nil => intro start; simp
  | cons first rest ih =>
    intro start
    simp only [List.foldl, ih, merge_is_none_only_for_two_nones,
      only_an_unrecorded_mention_claims_nothing, List.mem_cons, forall_eq_or_imp, and_assoc]

-- A row naming any delivery the table holds, or any delivery when no table was read, is never a
-- person's.
theorem a_row_naming_a_recorded_delivery_is_never_a_person (seen : List String) (row : Row)
    (m : Mention) (present : m ∈ row.mentions) (recorded : m.standing ≠ .unrecorded) :
    row.sender seen ≠ .person := by
  unfold Row.sender
  apply a_named_delivery_is_never_a_person
  intro none
  exact recorded
    ((a_row_claims_nothing_only_when_every_mention_is_unrecorded seen row.mentions).mp none m present)

theorem a_marked_row_counts_no_delivery (seen : List String) (row : Row) (rest : List Row)
    (isMarked : row.marked = true) :
    attributeAll seen (row :: rest) = row.sender seen :: attributeAll seen rest := by
  have none : row.counted = [] := by simp [Row.counted, counts, isMarked]
  simp [attributeAll, none]

theorem the_first_row_is_sent_and_the_second_naming_it_is_unknown (first second : Bool)
    (delivery : String) :
    attributeAll []
      [{ person := first, marked := false, mentions := [⟨delivery, .claimed⟩] },
       { person := second, marked := false, mentions := [⟨delivery, .claimed⟩] }] =
      [.sentByAc, .unknown] := by
  have fresh : rowClaim [] [⟨delivery, .claimed⟩] = .sent := rfl
  have used : rowClaim [delivery] [⟨delivery, .claimed⟩] = .doubtful := by
    simp [rowClaim, mentionClaim, merge]
  have counted (person : Bool) :
      Row.counted { person, marked := false, mentions := [⟨delivery, .claimed⟩] } = [delivery] := rfl
  simp only [attributeAll, Row.sender, counted, fresh, used, List.append_nil]
  cases first <;> cases second <;> decide

/-- What a worker may say about the commander's words at a task's creation. -/
inductive OriginWords where
  | verified | noneInScope | unknown
  deriving Repr, DecidableEq

/-- Only a linked creation scope whose recovery is verified can count the commander's messages;
a verified scope without one is distinct from a scope nobody can establish. An authority source
is no input, so it can never stand in for the request. -/
def originWords (linked verified : Bool) (commander : Nat) : OriginWords :=
  if linked && verified then (if commander == 0 then .noneInScope else .verified) else .unknown

theorem unlinked_origin_is_unknown (verified : Bool) (commander : Nat) :
    originWords false verified commander = .unknown := by simp [originWords]

theorem unverified_origin_is_unknown (linked : Bool) (commander : Nat) :
    originWords linked false commander = .unknown := by simp [originWords]

theorem no_commander_message_is_never_verified (linked verified : Bool) :
    originWords linked verified 0 ≠ .verified := by
  unfold originWords; split <;> simp

rust_module rules where
  emit_type Origin "#[derive(serde::Serialize, serde::Deserialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_fn classify
  emit_fn permitsHumanSource
  emit_type Sender "#[derive(serde::Serialize, serde::Deserialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_type Standing "#[derive(serde::Serialize, serde::Deserialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_type Claim "#[derive(serde::Serialize, serde::Deserialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_fn standing
  emit_fn mentionClaim
  emit_fn merge
  emit_fn marked
  emit_fn senderOf
  emit_fn counts
  emit_type Mention
  emit_type Row
  emit_fn rowClaim
  emit_fn Row.sender
  emit_fn Row.counted
  emit_type OriginWords "#[derive(serde::Serialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_fn originWords

def rustSource : String := "// Generated from journal/spec/SourceOrigin.lean.\n" ++ rules.rust

end AcSourceOrigin
