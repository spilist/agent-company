import Emit
import Lean
import Translate
namespace AcBoard
open AcJournal (Phase phases)

/-- Work that no longer changes: accepted by its consumer or cancelled. -/
def finished : Phase → Bool
  | .accepted | .cancelled => true
  | _ => false
/-- A new agent comment is eligible unless it is the decision already notified, or its
referenced task or goal has finished. Missing referenced work is not assumed unfinished. -/
def commentPush (registered duplicateDecision task goal : Bool)
    (phase : Option Phase) (closed : Option Bool) : Bool :=
  registered && !duplicateDecision &&
    (if task then (match phase with | some p => !finished p | none => false)
     else if goal then (match closed with | some c => !c | none => false)
     else true)
theorem an_unregistered_or_duplicate_comment_is_never_pushed
    (registered duplicate task goal : Bool) (phase : Option Phase) (closed : Option Bool)
    (notAgent : registered = false ∨ duplicate = true) :
    commentPush registered duplicate task goal phase closed = false := by
  rcases notAgent with h | h <;> simp [commentPush, h]
theorem a_finished_task_comment_is_never_pushed
    (registered duplicate goal : Bool) (phase : Phase) (closed : Option Bool)
    (done : finished phase = true) :
    commentPush registered duplicate true goal (some phase) closed = false := by
  simp [commentPush, done]
/-- A goal is closed once it has work and all of it is finished. -/
def goalClosed (work : List Phase) : Bool := !work.isEmpty && work.all finished
theorem a_goal_closes_exactly_when_it_has_work_and_all_of_it_is_finished (work : List Phase) :
    goalClosed work = true ↔ work ≠ [] ∧ ∀ phase ∈ work, finished phase = true := by
  cases work <;> simp [goalClosed]
/-- Whether a new goal may open below the open-goal WIP limit: only while the open count is
below the limit. Work under an existing goal is not a new goal and is not gated by this. -/
def wipRoom (openCount maxOpen : Nat) : Bool := openCount < maxOpen
theorem a_goal_opens_exactly_below_the_limit (openCount maxOpen : Nat) :
    wipRoom openCount maxOpen = true ↔ openCount < maxOpen := by simp [wipRoom]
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
  | answered | withdrawn | superseded | mending | stale | waiting | yours
  deriving Repr, DecidableEq

def asking (answered withdrawn superseded current mending mine : Bool) : Asking :=
  if answered then .answered
  else if withdrawn then .withdrawn
  else if superseded then .superseded
  else if mending then .mending
  else if !current then .stale
  else if !mine then .waiting
  else .yours

theorem only_the_respondent_of_a_current_open_question_is_asked
    (answered withdrawn superseded current mending mine : Bool) :
    asking answered withdrawn superseded current mending mine = .yours ↔
      (answered = false ∧ withdrawn = false ∧ superseded = false ∧ mending = false ∧ current = true ∧ mine = true) := by
  cases answered <;> cases withdrawn <;> cases superseded <;> cases current <;> cases mending <;> cases mine <;> decide

theorem a_closed_question_never_reads_as_mending
    (answered withdrawn superseded current mending mine : Bool) (done : answered = true ∨ withdrawn = true ∨ superseded = true) :
    asking answered withdrawn superseded current mending mine = .mending ↔
      answered = false ∧ withdrawn = false ∧ superseded = false ∧ mending = true := by
  cases answered <;> cases withdrawn <;> cases superseded <;> cases current <;> cases mending <;> cases mine <;>
    simp [asking] at done ⊢ <;> try decide

/-- A question the viewer must decide: open, current and asked of the viewer, in a conversation
whose work, if it has any, was not cancelled. -/
def decides (state : Asking) (work : Option Phase) : Bool := state == .yours && !(work == some .cancelled)

theorem a_question_is_a_decision_exactly_when_it_is_the_viewers_and_its_work_stands
    (answered withdrawn superseded current mending mine : Bool) (work : Option Phase) :
    decides (asking answered withdrawn superseded current mending mine) work = true ↔
      answered = false ∧ withdrawn = false ∧ superseded = false ∧ mending = false ∧ current = true ∧ mine = true ∧
        work ≠ some .cancelled := by
  cases answered <;> cases withdrawn <;> cases superseded <;> cases current <;> cases mending <;> cases mine <;> cases work <;>
    simp [decides, asking] <;> decide

theorem a_question_on_cancelled_work_is_not_a_decision (state : Asking) :
    decides state (some .cancelled) = false := by simp [decides]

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

/-- A question nobody has settled: still awaiting a response or a new proposal. -/
def unsettled : Asking → Bool
  | .answered | .withdrawn | .superseded => false
  | _ => true

/-- An explicit link can cross retro periods. Older stores also have unlinked questions. -/
def successor (answered withdrawn : Bool) (linked later : Option String) : Option String :=
  if withdrawn then none
  else if linked.isSome then linked
  else if answered then none
  else later

def canWithdraw (sameThread : Bool) (state : Asking) : Bool :=
  sameThread && unsettled state

inductive Replacement where
  | refuse | reuse | replace | fresh
  deriving Repr, DecidableEq

/-- A correction can still cite the last answered question when no other ask intervened. -/
def replacement (explicit matchesLast sameContent : Bool) (state : Asking) : Replacement :=
  if explicit then
    if matchesLast && (unsettled state || state == .answered) then .replace else .refuse
  else if !unsettled state then .fresh
  else if sameContent && (state == .waiting || state == .yours) then .reuse
  else .replace

def reviewAnswers (main commander : Bool) (state : Asking) (work : Option Phase) : Bool :=
  main && commander && state == .waiting && !(work == some .cancelled)

def possibleAnswer (commander comment sameThread later : Bool) : Bool :=
  commander && comment && sameThread && later

theorem withdrawal_settles_the_question (current mending mine : Bool) :
    unsettled (asking false true false current mending mine) = false := by
  simp [asking, unsettled]

/-- Whether a question leaves work undecided: it is unsettled, and it was asked in a conversation
about that work or names the work among what it affects. The work's phase plays no part, so a
question on accepted work still shows. -/
def undecided (task : String) (target : Option String) (affects : List String) (state : Asking) : Bool :=
  unsettled state && (target.toList ++ affects).contains task

theorem work_is_undecided_exactly_by_an_unsettled_question_about_it (task : String)
    (target : Option String) (affects : List String) (state : Asking) :
    undecided task target affects state = true ↔
      state ≠ .answered ∧ state ≠ .withdrawn ∧ state ≠ .superseded ∧ (target = some task ∨ task ∈ affects) := by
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
  /-- One of the conversation's questions `decides` for the viewer; Rust reads it from the same
  questions it lists as decisions. -/
  asked : Bool
  /-- The viewer is the consumer named by the conversation's task. -/
  consumer : Bool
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

def assessing (t : Thread) : Bool := t.phase == some .reported && t.consumer

def status (t : Thread) : Status :=
  if t.asked then .yourDecision
  else if t.outdated then .questionStale
  else if assessing t then .yourAssessment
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
  t.asked || t.outdated || (t.commander && t.framed && t.raised == .commander) || assessing t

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
    (quiet : t.asked = false ∧ assessing t = false ∧ t.outdated = false) :
    status t = .newInput := by simp [status, framed, changed, quiet]

def phaseLabel : Phase → String
  | .ready => "Ready for pickup" | .running => "In progress" | .waiting => "Waiting on a condition"
  | .reported => "Needs consumer assessment" | .accepted => "Complete" | .cancelled => "Cancelled"
/-- The words an owed wiki is listed with. -/
def wikiOwedLabel (owner : String) (proposed : Bool) : String := "Wiki owed · owner: " ++ owner ++ (if proposed then " · proposal exists" else " · proposal needed")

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

/-- The review status one line on a report card shows for that report's own commit.
A commit-bearing report whose source is uncredited, whose head changed, or whose receipt
is missing is unknown, never a pass; a blocked review stays blocked. Documented here and
drawn by the web client, which already shows the summary, evidence and assessment lines
beside it so the line repeats none of them. -/
inductive ReviewStatus where
  | unknown | pass | blocked
  deriving Repr, DecidableEq

def reviewStatus (hasCommit credited receiptPresent commitMatches blocked : Bool) : ReviewStatus :=
  if !hasCommit || !credited || !receiptPresent || !commitMatches then .unknown
  else if blocked then .blocked
  else .pass

theorem a_missing_receipt_is_unknown_not_a_pass (hasCommit credited commitMatches blocked : Bool) :
    reviewStatus hasCommit credited false commitMatches blocked = .unknown := by
  cases hasCommit <;> cases credited <;> cases commitMatches <;> cases blocked <;> simp [reviewStatus]

theorem a_changed_head_is_unknown_not_a_pass (hasCommit credited receiptPresent blocked : Bool) :
    reviewStatus hasCommit credited receiptPresent false blocked = .unknown := by
  cases hasCommit <;> cases credited <;> cases receiptPresent <;> cases blocked <;> simp [reviewStatus]

theorem a_commitless_report_is_unknown (credited receiptPresent commitMatches blocked : Bool) :
    reviewStatus false credited receiptPresent commitMatches blocked = .unknown := by simp [reviewStatus]

/-- Whether a comment may name a report: only when it names one, that report exists, and it
belongs to the same work the comment's conversation is about. An unbound comment is allowed. -/
def reportBound (hasReport found sameWork : Bool) : Bool :=
  !hasReport || (found && sameWork)

theorem an_unbound_comment_is_always_allowed (found sameWork : Bool) :
    reportBound false found sameWork = true := by simp [reportBound]

theorem a_named_report_binds_exactly_with_an_existing_same_work_report
    (found sameWork : Bool) :
    reportBound true found sameWork = (found && sameWork) := by simp [reportBound]

/-- How a report card's preview reads: nothing recorded for that commit, the preview service
cannot answer, or the preview address of that report's own commit. The first two carry no
address, so they cannot show another commit's screen or an earlier success. The web client
draws this; Rust has no enforcement point for it, so it is not emitted. -/
inductive Preview where
  | none | failed | ready
  deriving Repr, DecidableEq

/-- The preview of a report follows from that report alone: no commit means no preview, a
commit that cannot be reached through the file screen fails visibly, and a reachable commit
opens its own preview. It never borrows another commit's preview. -/
def previewOf (hasCommit filesBase : Bool) : Preview :=
  if !hasCommit then .none
  else if !filesBase then .failed
  else .ready

/-- The preview address for a report: the file screen with exactly that report's commit. -/
def previewUrl (base commit : String) : String := base ++ "?commit=" ++ commit

theorem a_report_without_a_commit_has_no_preview (filesBase : Bool) :
    previewOf false filesBase = .none := by simp [previewOf]

theorem a_commit_without_a_file_screen_fails_rather_than_shows_another_screen (filesBase : Bool)
    (h : filesBase = false) : previewOf true filesBase = .failed := by simp [previewOf, h]

theorem a_reachable_commit_previews_its_own_address (base commit : String) :
    previewOf true true = .ready ∧ previewUrl base commit = base ++ "?commit=" ++ commit := by
  simp [previewOf, previewUrl]

theorem a_failed_or_missing_preview_never_opens_an_address (hasCommit filesBase : Bool)
    (h : previewOf hasCommit filesBase ≠ .ready) :
    previewOf hasCommit filesBase = .none ∨ previewOf hasCommit filesBase = .failed := by
  cases hasCommit <;> cases filesBase <;> simp [previewOf] at h ⊢ <;> simp [h]
/-- Offered to an idle worker with a free slot exactly when ready, untaken, unheld, no predecessor. -/
def offerable (idle free ready taken held predecessor : Bool) : Bool :=
  idle && free && ready && !taken && !held && !predecessor
theorem an_offer_needs_all_six (idle free ready taken held predecessor : Bool) :
    offerable idle free ready taken held predecessor = true ↔
      idle = true ∧ free = true ∧ ready = true ∧ taken = false ∧ held = false ∧ predecessor = false := by
  cases idle <;> cases free <;> cases ready <;> cases taken <;> cases held <;> cases predecessor <;> decide
/-- Idle seconds since the latest finished or waiting report; never negative. -/
def idleSeconds (reportAt now : Nat) : Nat := now - reportAt
theorem idle_seconds_never_exceeds_now (reportAt now : Nat) : idleSeconds reportAt now ≤ now := by
  unfold idleSeconds; exact Nat.sub_le now reportAt

rust_module rules where
  emit_foreign Raised as Attention
  emit_foreign Level as Level
  emit_fn finished
  emit_fn commentPush
  emit_fn goalClosed
  emit_fn wipRoom
  emit_fn retroDue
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
  emit_fn offerable
  emit_fn idleSeconds

def rustSource : String :=
  "// Generated from journal/spec/Board.lean.\n" ++
  "use crate::journal::generated::Phase;\nuse crate::workspace::types::{Attention, Level};\n\n" ++ rules.rust

end AcBoard
