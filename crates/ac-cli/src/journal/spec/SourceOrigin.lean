import Lean
import Delivery

namespace AcSourceOrigin

-- Inputs are already validated, identity-bound observations; native role is not one.
inductive Origin where
  | unknown | human | internal | conflict
  deriving Repr, DecidableEq, BEq

def origins : List Origin := [.unknown, .human, .internal, .conflict]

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
  deriving Repr, DecidableEq, BEq

def senders : List Sender := [.unknown, .person, .sentByAc, .automated]

-- What the delivery table records about an identity a row names, relative to the row's session.
inductive Standing where
  | unrecorded | claimed | foreign | uncertain
  deriving Repr, DecidableEq, BEq

def standings : List Standing := [.unrecorded, .claimed, .foreign, .uncertain]

-- `phase` is none when the stored name is not a delivery phase.
def standing (tableRead recorded sameSession : Bool) (phase : Option AcDelivery.Phase) : Standing :=
  if !tableRead then .uncertain
  else if !recorded then .unrecorded
  else if !sameSession then .foreign
  else match phase with
    | some .submitted | some .received => .claimed
    | _ => .uncertain

inductive Claim where
  | none | sent | doubtful
  deriving Repr, DecidableEq, BEq

def claims : List Claim := [.none, .sent, .doubtful]

def mentionClaim (standing : Standing) (seen : Bool) : Claim :=
  match standing with
  | .unrecorded => .none
  | .claimed => if seen then .doubtful else .sent
  | .foreign | .uncertain => .doubtful

def merge : Claim → Claim → Claim
  | .doubtful, _ | _, .doubtful => .doubtful
  | .sent, _ | _, .sent => .sent
  | .none, .none => .none

def marked (automated metaRow summary sidechain headless : Bool) : Bool :=
  automated || metaRow || summary || sidechain || headless

def senderOf (person marked : Bool) (claim : Claim) : Sender :=
  match classify person (marked || claim != .none) with
  | .human => .person
  | .unknown => .unknown
  | .internal => if marked then .automated else if claim == .sent then .sentByAc else .unknown
  | .conflict => if !marked && claim == .sent then .sentByAc else .unknown

-- A marked row is settled by its marks, so it does not use up a delivery.
def counts (marked : Bool) (standing : Standing) : Bool :=
  !marked && standing == .claimed

structure Mention where
  delivery : Nat
  standing : Standing
  deriving Repr

-- A row carries nothing about whether its branch was continued after a rewind.
structure Row where
  person : Bool
  marked : Bool
  mentions : List Mention
  deriving Repr

def rowClaim (seen : List Nat) (mentions : List Mention) : Claim :=
  mentions.foldl (fun claim m => merge claim (mentionClaim m.standing (seen.contains m.delivery))) .none

def Row.sender (seen : List Nat) (row : Row) : Sender :=
  senderOf row.person row.marked (rowClaim seen row.mentions)

def Row.counted (row : Row) : List Nat :=
  (row.mentions.filter fun m => counts row.marked m.standing).map (·.delivery)

def attributeAll : List Nat → List Row → List Sender
  | _, [] => []
  | seen, row :: rest => row.sender seen :: attributeAll (row.counted ++ seen) rest

theorem person_needs_a_recorded_person_and_nothing_else (person marked : Bool) (claim : Claim) :
    senderOf person marked claim = .person ↔ (person = true ∧ marked = false ∧ claim = .none) := by
  cases person <;> cases marked <;> cases claim <;> decide

theorem person_agrees_with_the_source_rule (person marked : Bool) (claim : Claim) :
    senderOf person marked claim = .person ↔
      permitsHumanSource person (marked || claim != .none) = true := by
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

theorem claimed_needs_a_certain_delivery_of_the_same_session
    (tableRead recorded sameSession : Bool) (phase : Option AcDelivery.Phase)
    (h : standing tableRead recorded sameSession phase = .claimed) :
    tableRead = true ∧ recorded = true ∧ sameSession = true ∧
      (phase = some .submitted ∨ phase = some .received) := by
  cases tableRead <;> cases recorded <;> cases sameSession <;>
    first
    | exact absurd h (by decide)
    | (cases phase with
       | none => exact absurd h (by decide)
       | some p => cases p <;> first | exact absurd h (by decide) | simp)

theorem a_foreign_uncertain_or_repeated_mention_is_doubtful (standing : Standing) (seen : Bool)
    (h : standing = .foreign ∨ standing = .uncertain ∨ (standing = .claimed ∧ seen = true)) :
    mentionClaim standing seen = .doubtful := by
  cases standing <;> cases seen <;> first | rfl | (exfalso; revert h; decide)

theorem merge_keeps_doubt_left (claim : Claim) : merge .doubtful claim = .doubtful := by
  cases claim <;> rfl

theorem merge_keeps_doubt_right (claim : Claim) : merge claim .doubtful = .doubtful := by
  cases claim <;> rfl

theorem doubt_survives_later_mentions (seen : List Nat) (mentions : List Mention) :
    mentions.foldl (fun claim m => merge claim (mentionClaim m.standing (seen.contains m.delivery)))
      .doubtful = .doubtful := by
  induction mentions with
  | nil => rfl
  | cons m rest ih => simpa [List.foldl, merge_keeps_doubt_left] using ih

theorem one_doubtful_mention_makes_the_row_doubtful (seen : List Nat) (mentions : List Mention)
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
theorem a_delivery_already_counted_is_never_sent_or_a_person (seen : List Nat) (row : Row)
    (m : Mention) (present : m ∈ row.mentions) (claimed : m.standing = .claimed)
    (used : m.delivery ∈ seen) :
    row.sender seen ≠ .sentByAc ∧ row.sender seen ≠ .person := by
  have doubt : rowClaim seen row.mentions = .doubtful :=
    one_doubtful_mention_makes_the_row_doubtful seen row.mentions m present (by
      simp [mentionClaim, claimed, used])
  unfold Row.sender
  rw [doubt]
  exact a_doubtful_delivery_is_never_sent_or_a_person row.person row.marked

theorem a_counted_delivery_stays_counted (seen : List Nat) (row : Row) (delivery : Nat)
    (used : delivery ∈ seen) : delivery ∈ row.counted ++ seen :=
  List.mem_append.mpr (Or.inr used)

-- At most one row per delivery: once a delivery is counted, no later row naming it is sent by ac
-- or a person's.
theorem a_delivery_counts_for_one_row (rows : List Row) :
    ∀ (seen : List Nat) (delivery : Nat), delivery ∈ seen →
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

theorem no_readable_table_is_uncertain (recorded sameSession : Bool)
    (phase : Option AcDelivery.Phase) : standing false recorded sameSession phase = .uncertain := rfl

theorem only_an_unrecorded_mention_claims_nothing (standing : Standing) (seen : Bool) :
    mentionClaim standing seen = .none ↔ standing = .unrecorded := by
  cases standing <;> cases seen <;> decide

theorem merge_is_none_only_for_two_nones (left right : Claim) :
    merge left right = .none ↔ (left = .none ∧ right = .none) := by
  cases left <;> cases right <;> decide

theorem a_row_claims_nothing_only_when_every_mention_is_unrecorded (seen : List Nat)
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
theorem a_row_naming_a_recorded_delivery_is_never_a_person (seen : List Nat) (row : Row)
    (m : Mention) (present : m ∈ row.mentions) (recorded : m.standing ≠ .unrecorded) :
    row.sender seen ≠ .person := by
  unfold Row.sender
  apply a_named_delivery_is_never_a_person
  intro none
  exact recorded
    ((a_row_claims_nothing_only_when_every_mention_is_unrecorded seen row.mentions).mp none m present)

theorem a_marked_row_counts_no_delivery (seen : List Nat) (row : Row) (rest : List Row)
    (isMarked : row.marked = true) :
    attributeAll seen (row :: rest) = row.sender seen :: attributeAll seen rest := by
  have none : row.counted = [] := by simp [Row.counted, counts, isMarked]
  simp [attributeAll, none]

theorem the_first_row_is_sent_and_the_second_naming_it_is_unknown (first second : Bool)
    (delivery : Nat) :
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

def Origin.name : Origin → String
  | .unknown => "Unknown" | .human => "Human" | .internal => "Internal" | .conflict => "Conflict"

def Sender.name : Sender → String
  | .unknown => "Unknown" | .person => "Person" | .sentByAc => "SentByAc" | .automated => "Automated"

def Standing.name : Standing → String
  | .unrecorded => "Unrecorded" | .claimed => "Claimed" | .foreign => "Foreign"
  | .uncertain => "Uncertain"

def Claim.name : Claim → String
  | .none => "None" | .sent => "Sent" | .doubtful => "Doubtful"

def rustEnum (name : String) (variants : List String) : String :=
  "#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]\n" ++
  "#[serde(rename_all = \"snake_case\")]\npub enum " ++ name ++ " {\n" ++
  String.join (variants.map fun s => "    " ++ s ++ ",\n") ++ "}\n\n"

def bools : List Bool := [false, true]

def certainPhases : List AcDelivery.Phase :=
  AcDelivery.phases.filter fun p => standing true true true (some p) == .claimed

def statementSource : String :=
  "\n" ++ rustEnum "Sender" (senders.map Sender.name) ++ rustEnum "Standing" (standings.map Standing.name) ++
  rustEnum "Claim" (claims.map Claim.name) ++
  "/// What the delivery table records about an identity a row names; `phase` is the stored name.\n" ++
  "#[rustfmt::skip]\npub fn standing(table_read: bool, recorded: bool, same_session: bool, phase: &str) -> Standing {\n" ++
  "    let certain = matches!(phase, " ++
  String.intercalate " | " (certainPhases.map fun p => "\"" ++ p.name.toLower ++ "\"") ++ ");\n" ++
  "    match (table_read, recorded, same_session, certain) {\n" ++
  String.join (bools.flatMap fun t => bools.flatMap fun r => bools.flatMap fun s => bools.map fun c =>
    s!"        ({t}, {r}, {s}, {c}) => Standing::{(standing t r s (if c then some .submitted else none)).name},\n") ++
  "    }\n}\n\n" ++
  "pub fn marked(automated: bool, meta: bool, summary: bool, sidechain: bool, headless: bool) -> bool {\n" ++
  "    automated || meta || summary || sidechain || headless\n}\n\n" ++
  "#[rustfmt::skip]\npub fn mention_claim(standing: Standing, seen: bool) -> Claim {\n    match (standing, seen) {\n" ++
  String.join (standings.flatMap fun s => bools.map fun b =>
    s!"        (Standing::{s.name}, {b}) => Claim::{(mentionClaim s b).name},\n") ++ "    }\n}\n\n" ++
  "#[rustfmt::skip]\npub fn merge(left: Claim, right: Claim) -> Claim {\n    match (left, right) {\n" ++
  String.join (claims.flatMap fun a => claims.map fun b =>
    s!"        (Claim::{a.name}, Claim::{b.name}) => Claim::{(merge a b).name},\n") ++ "    }\n}\n\n" ++
  "#[rustfmt::skip]\npub fn attribute(person: bool, marked: bool, claim: Claim) -> Sender {\n    match (person, marked, claim) {\n" ++
  String.join (bools.flatMap fun p => bools.flatMap fun m => claims.map fun c =>
    s!"        ({p}, {m}, Claim::{c.name}) => Sender::{(senderOf p m c).name},\n") ++ "    }\n}\n\n" ++
  "#[rustfmt::skip]\npub fn counts(marked: bool, standing: Standing) -> bool {\n    match (marked, standing) {\n" ++
  String.join (bools.flatMap fun m => standings.map fun s =>
    s!"        ({m}, Standing::{s.name}) => {counts m s},\n") ++ "    }\n}\n\n" ++
  "pub struct Mention {\n    pub delivery: String,\n    pub standing: Standing,\n}\n\n" ++
  "pub struct Row {\n    pub person: bool,\n    pub marked: bool,\n    pub mentions: Vec<Mention>,\n}\n\n" ++
  "/// Attributes rows in archive order; a delivery counts for the first unmarked row naming it.\n" ++
  "#[rustfmt::skip]\npub fn attribute_all(rows: &[Row]) -> Vec<Sender> {\n" ++
  "    let mut seen = std::collections::HashSet::new();\n" ++
  "    rows.iter().map(|row| {\n" ++
  "        let claim = row.mentions.iter().fold(Claim::None, |claim, mention| {\n" ++
  "            merge(claim, mention_claim(mention.standing, seen.contains(mention.delivery.as_str())))\n        });\n" ++
  "        for mention in &row.mentions {\n            if counts(row.marked, mention.standing) {\n" ++
  "                seen.insert(mention.delivery.as_str());\n            }\n        }\n" ++
  "        attribute(row.person, row.marked, claim)\n    }).collect()\n}\n"

def rustSource : String :=
  "// Generated from journal/spec/SourceOrigin.lean.\n" ++
  "#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]\n" ++
  "#[serde(rename_all = \"snake_case\")]\npub enum Origin {\n" ++
  String.join (origins.map fun o => "    " ++ o.name ++ ",\n") ++ "}\n\n" ++
  "pub fn classify(human: bool, internal: bool) -> Origin {\n    match (human, internal) {\n" ++
  String.join ([false, true].flatMap fun h => [false, true].map fun i =>
    s!"        ({h}, {i}) => Origin::{(classify h i).name},\n") ++
  "    }\n}\n\n" ++
  "pub fn permits_human_source(human: bool, internal: bool) -> bool {\n    match (human, internal) {\n" ++
  String.join ([false, true].flatMap fun h => [false, true].map fun i =>
    s!"        ({h}, {i}) => {permitsHumanSource h i},\n") ++
  "    }\n}\n" ++ statementSource

open Lean in
def evaluate (item : Json) : Except String Json := do
  match ← item.getObjValAs? String "check" with
  | "standing" =>
    let name ← item.getObjValAs? String "phase"
    return toJson (standing (← item.getObjValAs? Bool "table_read") (← item.getObjValAs? Bool "recorded")
      (← item.getObjValAs? Bool "same_session")
      (AcDelivery.phases.find? fun p => p.name.toLower == name)).name
  | "marked" =>
    return toJson (marked (← item.getObjValAs? Bool "automated") (← item.getObjValAs? Bool "meta")
      (← item.getObjValAs? Bool "summary") (← item.getObjValAs? Bool "sidechain")
      (← item.getObjValAs? Bool "headless"))
  | "rows" =>
    let rows ← (← (← item.getObjVal? "rows").getArr?).toList.mapM fun row => do
      let mentions ← (← (← row.getObjVal? "mentions").getArr?).toList.mapM fun m => do
        let name ← m.getObjValAs? String "standing"
        let some standing := standings.find? (fun s => s.name == name) | throw "unknown standing"
        return ({ delivery := ← m.getObjValAs? Nat "delivery", standing } : Mention)
      return ({ person := ← row.getObjValAs? Bool "person", marked := ← row.getObjValAs? Bool "marked",
                mentions } : Row)
    return toJson ((attributeAll [] rows).map Sender.name)
  | _ => throw "unknown check"

end AcSourceOrigin
