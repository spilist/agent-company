import Board.Work
import Board.Questions
import Board.Reviews
import Emit
import Lean
import Translate
namespace AcBoard
open AcJournal (Phase phases)

/-- A configured decision route needs an endpoint and explicit consent. -/
def decisionEnabled (routed endpoint consent : Bool) : Bool :=
  routed && endpoint && consent

/-- Recheck the device even for legacy events already in the outbox. -/
def decisionPush (enabled decision newer : Bool) : Bool :=
  enabled && decision && newer

theorem decision_push_exactly_when (routed endpoint consent decision newer : Bool) :
    decisionPush (decisionEnabled routed endpoint consent) decision newer = true ↔
    routed = true ∧ endpoint = true ∧ consent = true ∧ decision = true ∧ newer = true := by
  simp [decisionPush, decisionEnabled, and_assoc]

/-- Whether a periodic retro is due: the last window end plus the period has been reached, in
unix seconds read by the controller. `lastDue = 0` means no retro yet, so the first retro is due
once the first scheduled KST time is reached. Written without an addition past `now` so the
translated Rust cannot overflow a `u64`. -/
def retroDue (lastDue now periodSecs : Nat) : Bool :=
  periodSecs ≤ now && lastDue ≤ now - periodSecs

theorem a_retro_is_due_exactly_when_last_plus_period_has_been_reached
    (lastDue now periodSecs : Nat) :
    retroDue lastDue now periodSecs = true ↔ lastDue + periodSecs ≤ now := by
  simp [retroDue]; omega

/-- What the retro conversation recorded, after the acceptance, about whether the problem the work
addressed came back: nothing yet, an improvement, a recurrence, no chance to compare yet, or an
explicit stop. -/
inductive Effect where
  | unobserved | improved | recurred | notYet | stopped
  deriving Repr, DecidableEq

/-- An improvement counts only when a retro after the first one that listed the acceptance was
posted before the claim (`compared`), so the first look never settles it; an unproven one reads as no chance yet. -/
def effectSeen (claimed : Effect) (compared : Bool) : Effect :=
  if compared then claimed else match claimed with | .improved => .notYet | other => other

theorem an_improvement_needs_a_comparison_after_the_first_look (claimed : Effect) :
    effectSeen claimed false = .improved → False := by
  cases claimed <;> simp [effectSeen]

theorem a_compared_claim_is_read_as_made (claimed : Effect) :
    effectSeen claimed true = claimed := by
  cases claimed <;> simp [effectSeen]

/-- Whether the effect still needs a comparison; an acceptance of the measure is not one. -/
def effectOpen : Effect → Bool
  | .unobserved => true | .recurred => true | .notYet => true
  | .improved => false | .stopped => false

/-- Follow directly linked work until it ends, and after an acceptance until its effect is
observed as improved or stopped; a fresh acceptance is always shown once. -/
def retroAction (phase : Phase) (freshAcceptance : Bool) (effect : Effect) : Bool :=
  !finished phase || (phase == .accepted && (freshAcceptance || effectOpen effect))

theorem retro_action_exactly_when_open_or_accepted_without_a_closed_effect
    (phase : Phase) (fresh : Bool) (effect : Effect) :
    retroAction phase fresh effect = true ↔
    phase = .ready ∨ phase = .running ∨ phase = .waiting ∨ phase = .reported ∨
      (phase = .accepted ∧ (fresh = true ∨ effect = .unobserved ∨ effect = .recurred ∨
        effect = .notYet)) := by
  cases phase <;> cases fresh <;> cases effect <;> decide

theorem an_accepted_work_stays_until_improved_or_stopped (effect : Effect) :
    retroAction .accepted false effect = true ↔ effect ≠ .improved ∧ effect ≠ .stopped := by
  cases effect <;> decide

theorem an_acceptance_alone_never_closes_the_effect :
    effectOpen .unobserved = true := by decide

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

/-- The goal a question belongs to: the mission its conversation is about, or the mission of the
task it is about. -/
def goalOf (target : Option String) (missions : List String) (journal : List Work) : Option String :=
  match target with
  | some id =>
    if !(missions.filter (· == id)).isEmpty then some id
    else journal.findSome? fun work => if work.task == id then some work.mission else none
  | none => none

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

/-- The board a conversation is drawn on: its goal's, or `none` for the board of everything else
(main, sessions and documents). -/
def boardOf (goal : Option String) : Option String := goal

theorem a_conversation_is_on_its_goals_board_and_otherwise_on_the_board_of_everything_else
    (goal : Option String) (id : String) :
    (boardOf goal = some id ↔ goal = some id) ∧ (boardOf goal = none ↔ goal = none) := by
  simp [boardOf]

/-- The area a goal belongs to, from the areas that goals name; a goal that names none, and
every conversation outside a goal, has no area, and nothing guesses one. -/
def areaOf (goal : Option String) (claims : List (String × String)) : Option String :=
  match goal with
  | some id => claims.findSome? fun pair => if pair.1 == id then some pair.2 else none
  | none => none

theorem a_conversation_outside_a_goal_has_no_area (claims : List (String × String)) :
    areaOf none claims = none := by simp [areaOf]

theorem no_area_is_found_where_no_goal_names_one (goal : Option String) :
    areaOf goal [] = none := by cases goal <;> simp [areaOf]

/-- How one completion condition is drawn: from its task's phase and whether a question leaves it
undecided. Lines inside one task share its mark, as the task is the unit that is judged. -/
inductive Square where
  | met | unmet | undecided | dropped
  deriving Repr, DecidableEq

def conditionSquare (phase : Phase) (undecided : Bool) : Square :=
  if undecided then .undecided
  else match phase with
    | .accepted => .met
    | .cancelled => .dropped
    | _ => .unmet

theorem a_condition_is_met_only_when_its_task_is_accepted_and_nothing_is_undecided
    (phase : Phase) (undecided : Bool) :
    conditionSquare phase undecided = .met ↔ phase = .accepted ∧ undecided = false := by
  cases phase <;> cases undecided <;> simp [conditionSquare]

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
  /-- One of the conversation's questions `decides` for the viewer; Rust reads it from the same
  questions it lists as decisions. -/
  asked : Bool
  /-- The viewer owns the next assessment according to the goal's turn. -/
  assessing : Bool
  /-- An open question's subject changed after it was asked, so it must be asked again. -/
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

/-- Whether a completed conversation owes its conclusion wiki: completed, not published and not dismissed. -/
def wikiOutstanding (completed published dismissed : Bool) : Bool := completed && !published && !dismissed
/-- Whether a new proposal is needed: outstanding without a current proposal; this only hides the action. -/
def needsNewProposal (outstanding proposed : Bool) : Bool := outstanding && !proposed
theorem an_outstanding_wiki_is_cleared_by_publication (completed dismissed : Bool) : wikiOutstanding completed true dismissed = false := by simp [wikiOutstanding]
theorem an_outstanding_wiki_is_cleared_by_dismissal (completed published : Bool) : wikiOutstanding completed published true = false := by simp [wikiOutstanding]
theorem a_new_proposal_is_needed_exactly_when_outstanding_without_one (outstanding proposed : Bool) : needsNewProposal outstanding proposed = true ↔ outstanding = true ∧ proposed = false := by cases outstanding <;> cases proposed <;> simp [needsNewProposal]
theorem a_current_proposal_hides_the_action_but_keeps_the_obligation (outstanding : Bool) : needsNewProposal outstanding true = false := by cases outstanding <;> simp [needsNewProposal]

def assessing (consumer questionOpen held queued : Bool) (phase : Phase) : Bool :=
  consumer && turnNext held queued (pulseTurn false questionOpen phase) phase == .assess

theorem assessment_exactly_for_unblocked_report (c u h q : Bool) (p : Phase) :
    assessing c u h q p = (p == .reported && c && !u && !h && !q) := by
  cases p <;> cases c <;> cases u <;> cases h <;> cases q <;> decide

/-- The queue step is none once the queue is done, so an installed report is assessed as unqueued
and the installed-report notice, which reads only `done` rows, leaves its row unqueued. -/
theorem an_installed_report_is_assessed_as_unqueued (c u h a e p r m b : Bool) (ph : Phase) :
    assessing c u h (queueStep a e true p r m b).isSome ph = assessing c u h false ph := by
  simp [queue_step_exactly_while_pending]

def status (t : Thread) : Status :=
  if t.asked then .yourDecision
  else if t.outdated then .questionStale
  else if t.assessing then .yourAssessment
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
  t.asked || t.outdated || (t.commander && t.framed && t.raised == .commander) || t.assessing

/-- What needs the viewer without a question: a stale question that must be asked again,
an assessment that is theirs to give, or an interpretation that asks the commander to look. -/
def alsoNeedsMe (t : Thread) : Bool := !t.asked && needsMe t

theorem what_needs_the_viewer_is_a_decision_or_listed_beside_the_decisions (t : Thread) :
    needsMe t = true ↔ t.asked = true ∨ alsoNeedsMe t = true := by
  cases asked : t.asked <;> simp [alsoNeedsMe, needsMe, asked]

theorem a_decision_is_never_listed_again_beside_the_decisions (t : Thread) (asked : t.asked = true) :
    alsoNeedsMe t = false := by simp [alsoNeedsMe, asked]

theorem a_decision_asked_of_the_viewer_comes_first (t : Thread) (asked : t.asked = true) :
    status t = .yourDecision := by simp [status, asked]

theorem what_is_called_the_viewers_needs_the_viewer (t : Thread)
    (named : status t = .yourDecision ∨ status t = .questionStale ∨ status t = .yourAssessment ∨ status t = .yourAttention) :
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
    (quiet : t.asked = false ∧ t.assessing = false ∧ t.outdated = false) :
    status t = .newInput := by simp [status, framed, changed, quiet]

/-- The words an owed wiki is listed with. -/
def wikiOwedLabel (owner : String) (proposed : Bool) : String := "Wiki owed · owner: " ++ owner ++ (if proposed then " · proposal exists" else " · proposal needed")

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
  | .questionStale => "Question must be asked again" | .newInput => "New input to consider"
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

/-- Whether a comment may name a report: only when it names one, that report exists, and it
belongs to the same work the comment's conversation is about. An unbound comment is allowed. -/
def reportBound (hasReport found sameWork : Bool) : Bool :=
  !hasReport || (found && sameWork)

theorem an_unbound_comment_is_always_allowed (found sameWork : Bool) :
    reportBound false found sameWork = true := by simp [reportBound]

theorem a_named_report_binds_exactly_with_an_existing_same_work_report
    (found sameWork : Bool) :
    reportBound true found sameWork = (found && sameWork) := by simp [reportBound]

rust_module rules where
  emit_foreign Raised as Attention
  emit_foreign Level as Level
  emit_fn finished
  emit_fn phases
  emit_fn finishedPhases
  emit_fn decisionEnabled
  emit_fn decisionPush
  emit_fn goalClosed
  emit_fn wipRoom
  emit_fn retroDue
  emit_type Effect "#[derive(serde::Serialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_fn effectSeen
  emit_fn effectOpen
  emit_fn retroAction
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
  emit_fn boardOf
  emit_fn areaOf
  emit_type Square "#[derive(serde::Serialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_fn conditionSquare
  emit_fn unsettled
  emit_fn successor
  emit_fn canWithdraw
  emit_type Replacement
  emit_fn replacement
  emit_fn reviewAnswers
  emit_fn possibleAnswer
  emit_fn undecided
  emit_fn met
  emit_fn dropped
  emit_fn untouched
  emit_fn settled
  emit_type WaitRole
  emit_fn waitRole
  emit_fn queueStep
  emit_type Turn "#[derive(serde::Serialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_fn pulseTurn
  emit_type Next "#[derive(serde::Serialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_fn turnNext
  emit_type Since "#[derive(serde::Serialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_fn turnSince
  emit_fn reopenedAt
  emit_fn pulseBefore
  emit_fn turnWho
  emit_fn formerMain
  emit_fn acceptedBefore
  emit_fn latestKnown
  emit_fn pulseShown
  emit_fn datesAcceptance
  emit_type WaitHolder
  emit_fn waitHolder
  emit_type WaitEnd
  emit_fn waitEnd
  emit_type Status
  emit_type Thread
  emit_fn wikiOutstanding
  emit_fn needsNewProposal
  emit_fn assessing
  emit_fn status
  emit_fn needsMe
  emit_fn alsoNeedsMe
  emit_fn phaseLabel
  emit_fn wikiOwedLabel
  emit_fn workLabel
  emit_fn Status.name
  emit_fn Status.label
  emit_type Mark "#[derive(serde::Serialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_fn mark
  emit_fn urgency
  emit_fn reportBound
  emit_type ReviewStatus "#[derive(serde::Serialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_fn findingUnresolved
  emit_fn reviewBlocking
  emit_fn reviewCovered
  emit_fn reviewStatus
  emit_fn offerable
  emit_fn idleSeconds

def rustSource : String :=
  "// Generated from journal/spec/Board.lean.\n" ++
  "use crate::journal::generated::Phase;\nuse crate::workspace::types::{Attention, Level};\n\n" ++ rules.rust

end AcBoard
