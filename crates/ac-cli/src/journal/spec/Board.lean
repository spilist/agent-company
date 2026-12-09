import Emit
import Lean
import Translate
namespace AcBoard
open AcJournal (Phase phases)

/-- Work that no longer changes: accepted by its consumer or cancelled. -/
def finished : Phase → Bool
  | .accepted | .cancelled => true
  | _ => false

/-- A goal is closed once it has work and all of it is finished. -/
def goalClosed (work : List Phase) : Bool := !work.isEmpty && work.all finished

theorem a_goal_closes_exactly_when_it_has_work_and_all_of_it_is_finished (work : List Phase) :
    goalClosed work = true ↔ work ≠ [] ∧ ∀ phase ∈ work, finished phase = true := by
  cases work <;> simp [goalClosed]

/-- Whether a journal entry was recorded before the interpretation; times are milliseconds and
`none` is a time that could not be read. -/
def earlier (frame : Nat) : Option Nat → Bool
  | some entry => entry < frame
  | none => false

/-- An interpretation stands while the conversation's basis is the one it read and every journal
entry about the work it concerns was recorded before it. -/
def frameCurrent (basis : Bool) (frame : Option Nat) (entries : List (Option Nat)) : Bool :=
  basis && match frame with
    | some recorded => entries.all (earlier recorded)
    | none => false

theorem an_entry_is_earlier_exactly_when_its_time_is_read_and_precedes (frame : Nat)
    (entry : Option Nat) : earlier frame entry = true ↔ ∃ time, entry = some time ∧ time < frame := by
  cases entry <;> simp [earlier]

theorem an_interpretation_stands_exactly_on_its_basis_with_every_entry_read_and_earlier
    (basis : Bool) (frame : Option Nat) (entries : List (Option Nat)) :
    frameCurrent basis frame entries = true ↔
      basis = true ∧ ∃ recorded, frame = some recorded ∧
        ∀ entry ∈ entries, ∃ time, entry = some time ∧ time < recorded := by
  cases frame <;>
    simp [frameCurrent, List.all_eq_true, an_entry_is_earlier_exactly_when_its_time_is_read_and_precedes]

theorem an_unreadable_time_never_establishes_currency (basis : Bool) (frame : Option Nat)
    (entries : List (Option Nat)) :
    frameCurrent basis none entries = false ∧
      (none ∈ entries → frameCurrent basis frame entries = false) := by
  refine ⟨by simp [frameCurrent], fun unread => ?_⟩
  cases stands : frameCurrent basis frame entries
  · rfl
  · obtain ⟨_, _, _, all⟩ :=
      (an_interpretation_stands_exactly_on_its_basis_with_every_entry_read_and_earlier
        basis frame entries).mp stands
    obtain ⟨_, read, _⟩ := all none unread
    cases read

/-- A journal task and the mission it belongs to, by id. -/
structure Work where
  task : String
  mission : String

/-- What an interpretation names: its conversation's target, its links, and what that conversation
was interpreted into. `interpretations` pairs a conversation with the mission or task made from it. -/
def named (thread : String) (target : Option String) (links : List String)
    (interpretations : List (String × String)) : List String :=
  target.toList ++ links ++ (interpretations.filter (·.1 == thread)).map (·.2)

def touches (names : List String) (work : Work) : Bool :=
  names.contains work.task || names.contains work.mission

/-- What an interpretation concerns: what it names, each named task's mission, and each named
mission's tasks. Missions and tasks are told apart by the journal, not by how they were named:
their ids are request keys, which the journal keeps distinct. -/
def concerned (names : List String) (journal : List Work) : List String :=
  names ++ (journal.filter (touches names)).flatMap fun work => [work.task, work.mission]

theorem what_an_interpretation_names (thread object : String) (target : Option String)
    (links : List String) (interpretations : List (String × String)) :
    object ∈ named thread target links interpretations ↔
      target = some object ∨ object ∈ links ∨ (thread, object) ∈ interpretations := by
  simp [named]

theorem a_sibling_conversations_interpretation_is_not_named (thread other object : String)
    (target : Option String) (links : List String) (interpretations : List (String × String))
    (sibling : other ≠ thread) :
    named thread target links ((other, object) :: interpretations) =
      named thread target links interpretations := by
  have apart : (other == thread) = false := by simp [sibling]
  simp [named, List.filter, apart]

theorem what_an_interpretation_concerns (names : List String) (journal : List Work)
    (object : String) :
    object ∈ concerned names journal ↔
      object ∈ names ∨ ∃ work ∈ journal, (work.task ∈ names ∨ work.mission ∈ names) ∧
        (object = work.task ∨ object = work.mission) := by
  simp [concerned, touches, and_assoc]

theorem a_named_mission_brings_its_tasks (names : List String) (journal : List Work) (work : Work)
    (recorded : work ∈ journal) (linked : work.mission ∈ names) :
    work.task ∈ concerned names journal :=
  (what_an_interpretation_concerns names journal work.task).mpr
    (Or.inr ⟨work, recorded, Or.inr linked, Or.inl rfl⟩)

theorem a_named_task_brings_its_mission (names : List String) (journal : List Work) (work : Work)
    (recorded : work ∈ journal) (linked : work.task ∈ names) :
    work.mission ∈ concerned names journal :=
  (what_an_interpretation_concerns names journal work.mission).mpr
    (Or.inr ⟨work, recorded, Or.inl linked, Or.inr rfl⟩)

theorem unrelated_work_is_not_concerned (names : List String) (journal : List Work)
    (object : String) (unnamed : object ∉ names)
    (apart : ∀ work ∈ journal, (object = work.task ∨ object = work.mission) →
      work.task ∉ names ∧ work.mission ∉ names) :
    object ∉ concerned names journal := by
  intro found
  rcases (what_an_interpretation_concerns names journal object).mp found with h | ⟨work, recorded, linked, same⟩
  · exact unnamed h
  · rcases linked with h | h
    · exact (apart work recorded same).1 h
    · exact (apart work recorded same).2 h

/-- How a question reads to the one looking at it. -/
inductive Asking where
  | answered | superseded | stale | waiting | yours
  deriving Repr, DecidableEq

def asking (answered superseded current mine : Bool) : Asking :=
  if answered then .answered
  else if superseded then .superseded
  else if !current then .stale
  else if !mine then .waiting
  else .yours

theorem only_the_respondent_of_a_current_open_question_is_asked
    (answered superseded current mine : Bool) :
    asking answered superseded current mine = .yours ↔
      (answered = false ∧ superseded = false ∧ current = true ∧ mine = true) := by
  cases answered <;> cases superseded <;> cases current <;> cases mine <;> decide

/-- A question the viewer must decide: open, current and asked of the viewer. -/
def decides (state : Asking) : Bool := state == .yours

/-- A question as the board lists it: its id, its conversation and how it reads to the viewer.
The list rules below are the model of what Rust does with `decides` over the stored questions;
they are not translated, because a list of such records has more samples than the comparison takes. -/
structure Asked where
  question : String
  thread : String
  state : Asking

/-- The decisions level 0 lists first. `questions` come in the order they were asked, so the
question that has waited longest is first. -/
def decisions (questions : List Asked) : List Asked := questions.filter (decides ·.state)

/-- Whether a conversation holds a decision for the viewer; this is the `asked` fact its standing
and the count of what needs the viewer are read from. -/
def asksViewer (thread : String) (questions : List Asked) : Bool :=
  ((decisions questions).map (·.thread)).contains thread

/-- The goal a question belongs to: the mission its conversation is about, or the mission of the
task it is about. -/
def goalOf (target : Option String) (missions : List String) (journal : List Work) : Option String :=
  match target with
  | some id =>
    if !(missions.filter (· == id)).isEmpty then some id
    else journal.findSome? fun work => if work.task == id then some work.mission else none
  | none => none

theorem a_question_is_listed_exactly_when_it_is_open_current_and_asked_of_the_viewer
    (questions : List Asked) (asked : Asked) (answered superseded current mine : Bool)
    (read : asked.state = asking answered superseded current mine) :
    asked ∈ decisions questions ↔
      asked ∈ questions ∧ answered = false ∧ superseded = false ∧ current = true ∧ mine = true := by
  simp [decisions, decides, read, only_the_respondent_of_a_current_open_question_is_asked]

theorem a_stale_replaced_answered_or_anothers_question_is_not_a_decision (questions : List Asked)
    (asked : Asked) (other : asked.state ≠ .yours) : asked ∉ decisions questions := by
  simp [decisions, decides, other]

theorem the_list_keeps_the_order_the_questions_were_asked_in (questions : List Asked) :
    (decisions questions).Sublist questions := by simp [decisions]

theorem a_conversation_asks_the_viewer_exactly_when_the_list_holds_one_of_its_questions
    (thread : String) (questions : List Asked) :
    asksViewer thread questions = true ↔ ∃ asked ∈ decisions questions, asked.thread = thread := by
  simp [asksViewer]

theorem a_question_about_a_goal_or_its_work_belongs_to_that_goal (id : String)
    (missions : List String) (journal : List Work) (goal : String)
    (found : goalOf (some id) missions journal = some goal) :
    (goal = id ∧ id ∈ missions) ∨ ∃ work ∈ journal, work.task = id ∧ work.mission = goal := by
  simp only [goalOf] at found
  split at found
  · next named => exact Or.inl ⟨by simpa using found.symm, by simpa [List.filter_eq_nil_iff] using named⟩
  · obtain ⟨work, recorded, about⟩ := List.exists_of_findSome?_eq_some found
    split at about
    · next named => exact Or.inr ⟨work, recorded, by simpa using named, by simpa using about⟩
    · cases about

/-- A question nobody has settled: neither answered nor replaced by a later one. -/
def unsettled : Asking → Bool
  | .answered | .superseded => false
  | _ => true

/-- Whether a question leaves work undecided: it is unsettled, and it was asked in a conversation
about that work or names the work among what it affects. The work's phase plays no part, so a
question on accepted work still shows. -/
def undecided (task : String) (target : Option String) (affects : List String) (state : Asking) : Bool :=
  unsettled state && (target.toList ++ affects).contains task

theorem work_is_undecided_exactly_by_an_unsettled_question_about_it (task : String)
    (target : Option String) (affects : List String) (state : Asking) :
    undecided task target affects state = true ↔
      state ≠ .answered ∧ state ≠ .superseded ∧ (target = some task ∨ task ∈ affects) := by
  cases state <;> cases target <;> simp [undecided, unsettled, @eq_comm _ task]

/-- How much of a goal's work its consumer accepted, and how much was cancelled. -/
def met (work : List Phase) : Nat := (work.filter (· == .accepted)).length
def dropped (work : List Phase) : Nat := (work.filter (· == .cancelled)).length

theorem a_goal_closes_exactly_when_met_and_dropped_account_for_all_its_work (work : List Phase) :
    goalClosed work = true ↔ work ≠ [] ∧ met work + dropped work = work.length := by
  have bound : ∀ rest : List Phase, met rest + dropped rest ≤ rest.length := by
    intro rest
    induction rest with
    | nil => simp [met, dropped]
    | cons head tail step => cases head <;> simp +decide [met, dropped] at step ⊢ <;> omega
  have all : work.all finished = true ↔ met work + dropped work = work.length := by
    induction work with
    | nil => simp [met, dropped]
    | cons head tail step =>
      have limit := bound tail
      rw [List.all_cons, Bool.and_eq_true, step]
      cases head <;> simp +decide [met, dropped] at limit ⊢ <;> omega
  cases work <;> simp_all [goalClosed]

/-- A goal nobody has begun or questioned, which the board keeps to one line. -/
def untouched (asked : Bool) (work : List Phase) : Bool := !asked && work.all (· == .ready)

/-- Whom the latest interpretation asks to look. -/
inductive Raised where
  | owner | main | commander | none
  deriving Repr, DecidableEq

/-- What a conversation shows as its standing on the board. -/
inductive Status where
  | yourDecision | yourAssessment | questionStale | newInput | knowledgeStale | needsOwner
  | yourAttention | commanderAttention | mainToResolve | work (phase : Phase) | awaiting | conversation
  deriving Repr, DecidableEq

/-- The facts a conversation's standing is read from, for the one looking at it. -/
structure Thread where
  /-- A current open question names the viewer as its respondent. -/
  asked : Bool
  /-- The viewer is the consumer named by the conversation's task. -/
  consumer : Bool
  /-- An open question's context changed after it was asked. -/
  outdated : Bool
  framed : Bool
  /-- The latest interpretation is still current. -/
  current : Bool
  raised : Raised
  published : Bool
  /-- The adopted knowledge still matches its file and basis. -/
  verified : Bool
  phase : Option Phase
  owned : Bool
  /-- The viewer is the commander. -/
  commander : Bool
  /-- Unread input awaits the conversation's receiver. -/
  pending : Bool

def assessing (t : Thread) : Bool := t.phase == some .reported && t.consumer

def status (t : Thread) : Status :=
  if t.asked then .yourDecision
  else if assessing t then .yourAssessment
  else if t.outdated then .questionStale
  else if t.framed && !t.current then .newInput
  else if t.published && !t.verified then .knowledgeStale
  else match t.phase.filter finished with
    | some phase => .work phase
    | none =>
      if !t.owned then .needsOwner
      else if t.framed && t.raised == .commander then
        (if t.commander then .yourAttention else .commanderAttention)
      else if t.framed && t.raised == .main then .mainToResolve
      else match t.phase with
        | some phase => .work phase
        | none => if t.pending then .awaiting else .conversation

/-- Whether the conversation is counted among those that need the viewer. -/
def needsMe (t : Thread) : Bool :=
  t.asked || (t.commander && t.framed && t.raised == .commander) || assessing t

/-- What needs the viewer without a question: an assessment that is theirs to give, or an
interpretation that asks the commander to look. -/
def alsoNeedsMe (t : Thread) : Bool := !t.asked && needsMe t

theorem what_needs_the_viewer_is_a_listed_decision_or_listed_beside_them (t : Thread)
    (thread : String) (questions : List Asked) (fact : t.asked = asksViewer thread questions) :
    needsMe t = true ↔
      (∃ asked ∈ decisions questions, asked.thread = thread) ∨ alsoNeedsMe t = true := by
  rw [← a_conversation_asks_the_viewer_exactly_when_the_list_holds_one_of_its_questions, ← fact]
  cases asked : t.asked <;> simp [alsoNeedsMe, needsMe, asked]

theorem a_decision_asked_of_the_viewer_comes_first (t : Thread) (asked : t.asked = true) :
    status t = .yourDecision := by simp [status, asked]

theorem what_is_called_the_viewers_needs_the_viewer (t : Thread)
    (named : status t = .yourDecision ∨ status t = .yourAssessment ∨ status t = .yourAttention) :
    needsMe t = true := by
  unfold status at named
  unfold needsMe
  repeat' split at named
  all_goals simp_all

theorem finished_work_is_never_asked_for_an_owner_or_a_look (t : Thread) (phase : Phase)
    (done : finished phase = true) (work : t.phase = some phase) :
    status t ≠ .needsOwner ∧ status t ≠ .yourAttention ∧ status t ≠ .commanderAttention ∧
      status t ≠ .mainToResolve := by
  have kept : t.phase.filter finished = some phase := by simp [work, Option.filter, done]
  unfold status
  simp only [kept]
  refine ⟨?_, ?_, ?_, ?_⟩ <;> (repeat' split) <;> simp

theorem new_input_outranks_what_the_earlier_interpretation_asked (t : Thread)
    (framed : t.framed = true) (changed : t.current = false)
    (quiet : t.asked = false ∧ assessing t = false ∧ t.outdated = false) :
    status t = .newInput := by simp [status, framed, changed, quiet]

def phaseLabel : Phase → String
  | .ready => "Ready for pickup" | .running => "In progress" | .waiting => "Waiting on a condition"
  | .reported => "Needs consumer assessment" | .accepted => "Complete" | .cancelled => "Cancelled"

/-- The words a goal's work is listed with. A question the viewer must answer replaces them, and
another unsettled question comes before them; reported work awaits its judge. -/
def workLabel (yours asked : Bool) (phase : Phase) : String :=
  if yours then "Your decision"
  else (if asked then "Undecided · " else "") ++
    (if phase == .reported then "Awaiting judgement" else phaseLabel phase)

/-- The name a standing is reported under. -/
def Status.name : Status → String
  | .yourDecision => "your_decision" | .yourAssessment => "your_assessment"
  | .questionStale => "question_stale" | .newInput => "new_input" | .knowledgeStale => "knowledge_stale"
  | .needsOwner => "needs_owner" | .yourAttention => "your_attention"
  | .commanderAttention => "commander_attention" | .mainToResolve => "main_to_resolve"
  | .work _ => "work" | .awaiting => "awaiting" | .conversation => "conversation"

/-- The words a standing is shown with; work the commander has spoken on is marked as work so its
phase is not read as an answer to the message. -/
def Status.label (spoken : Bool) : Status → String
  | .yourDecision => "Your decision" | .yourAssessment => "Your assessment"
  | .questionStale => "Question needs updating" | .newInput => "New input to consider"
  | .knowledgeStale => "Knowledge needs review" | .needsOwner => "Needs an owner"
  | .yourAttention => "Your attention" | .commanderAttention => "Commander attention"
  | .mainToResolve => "Main to resolve" | .awaiting => "Awaiting a response"
  | .conversation => "Conversation"
  | .work phase => (if spoken then "Work · " else "") ++ phaseLabel phase

/-- How a message stands against what has been adopted and interpreted so far. -/
inductive Mark where
  | uncovered | recent | covered
  deriving Repr, DecidableEq

/-- `adopted` and `interpreted` count the messages the adopted knowledge and the latest
interpretation read; `index` is the message's place in its conversation from zero. -/
def mark (adopted interpreted : Option Nat) (index : Nat) : Mark :=
  if adopted.any (· ≤ index) then .uncovered
  else if interpreted.any (· ≤ index) then .recent
  else .covered

theorem a_message_is_uncovered_exactly_from_the_count_adoption_read (adopted interpreted : Option Nat)
    (index : Nat) :
    mark adopted interpreted index = .uncovered ↔ ∃ count, adopted = some count ∧ count ≤ index := by
  cases adopted <;> cases interpreted <;> simp [mark] <;> (repeat' split) <;> simp_all <;> omega

theorem a_message_is_recent_exactly_within_adoption_and_from_the_count_interpreted
    (adopted interpreted : Option Nat) (index : Nat) :
    mark adopted interpreted index = .recent ↔
      (∀ count, adopted = some count → index < count) ∧
        ∃ count, interpreted = some count ∧ count ≤ index := by
  cases adopted <;> cases interpreted <;> simp [mark] <;> (repeat' split) <;> simp_all <;> omega

inductive Level where
  | ok | attention | unknown
  deriving Repr, DecidableEq

/-- The order standing conditions are listed in; lower comes first. -/
def urgency : Level → Nat
  | .attention => 0 | .unknown => 1 | .ok => 2

theorem attention_is_listed_before_unknown_and_unknown_before_fine :
    urgency .attention < urgency .unknown ∧ urgency .unknown < urgency .ok := by decide

rust_module rules where
  emit_foreign Raised as Attention
  emit_foreign Level as Level
  emit_fn finished
  emit_fn goalClosed
  emit_fn earlier
  emit_fn frameCurrent
  emit_type Work
  emit_fn named
  emit_fn touches
  emit_fn concerned
  emit_type Asking "#[derive(serde::Serialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_fn asking
  emit_fn decides
  emit_fn goalOf
  emit_fn unsettled
  emit_fn undecided
  emit_fn met
  emit_fn dropped
  emit_fn untouched
  emit_type Status
  emit_type Thread
  emit_fn assessing
  emit_fn status
  emit_fn needsMe
  emit_fn alsoNeedsMe
  emit_fn phaseLabel
  emit_fn workLabel
  emit_fn Status.name
  emit_fn Status.label
  emit_type Mark "#[derive(serde::Serialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_fn mark
  emit_fn urgency

def rustSource : String :=
  "// Generated from journal/spec/Board.lean.\n" ++
  "use crate::journal::generated::Phase;\nuse crate::workspace::types::{Attention, Level};\n\n" ++ rules.rust

end AcBoard
