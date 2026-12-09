import Emit
import Lean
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
  deriving Repr, DecidableEq, BEq

def askings : List Asking := [.answered, .superseded, .stale, .waiting, .yours]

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

/-- Whom the latest interpretation asks to look. -/
inductive Raised where
  | owner | main | commander | none
  deriving Repr, DecidableEq, BEq

def raiseds : List Raised := [.owner, .main, .commander, .none]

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

def Status.name : Status → String
  | .yourDecision => "YourDecision" | .yourAssessment => "YourAssessment"
  | .questionStale => "QuestionStale" | .newInput => "NewInput" | .knowledgeStale => "KnowledgeStale"
  | .needsOwner => "NeedsOwner" | .yourAttention => "YourAttention"
  | .commanderAttention => "CommanderAttention" | .mainToResolve => "MainToResolve"
  | .work _ => "Work" | .awaiting => "Awaiting" | .conversation => "Conversation"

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

def plain : List Status := [.yourDecision, .yourAssessment, .questionStale, .newInput,
  .knowledgeStale, .needsOwner, .yourAttention, .commanderAttention, .mainToResolve, .awaiting,
  .conversation]

/-- How a message stands against what has been adopted and interpreted so far. -/
inductive Mark where
  | uncovered | recent | covered
  deriving Repr, DecidableEq, BEq

def marks : List Mark := [.uncovered, .recent, .covered]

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
  deriving Repr, DecidableEq, BEq

def levels : List Level := [.ok, .attention, .unknown]

/-- The order standing conditions are listed in; lower comes first. -/
def urgency : Level → Nat
  | .attention => 0 | .unknown => 1 | .ok => 2

theorem attention_is_listed_before_unknown_and_unknown_before_fine :
    urgency .attention < urgency .unknown ∧ urgency .unknown < urgency .ok := by decide

def Asking.name : Asking → String
  | .answered => "Answered" | .superseded => "Superseded" | .stale => "Stale"
  | .waiting => "Waiting" | .yours => "Yours"
def Raised.name : Raised → String
  | .owner => "Owner" | .main => "Main" | .commander => "Commander" | .none => "None"
def Mark.name : Mark → String
  | .uncovered => "Uncovered" | .recent => "Recent" | .covered => "Covered"
def Level.name : Level → String
  | .ok => "Ok" | .attention => "Attention" | .unknown => "Unknown"

def snake (name : String) : String :=
  String.ofList (name.toList.foldl (fun out c =>
    out ++ (if c.isUpper && !out.isEmpty then ['_', c.toLower] else [c.toLower])) [])

def shownEnum (name : String) (variants : List String) : String :=
  "#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]\n" ++
  "#[serde(rename_all = \"snake_case\")]\npub enum " ++ name ++ " {\n" ++
  String.join (variants.map fun v => "    " ++ v ++ ",\n") ++ "}\n\n"

def bools : List Bool := [false, true]

def rustSource : String :=
  "// Generated from journal/spec/Board.lean.\n" ++
  "use crate::journal::generated::Phase;\nuse crate::workspace::types::{Attention, Level};\n\n" ++
  "/// Work that no longer changes: accepted by its consumer or cancelled.\npub fn finished(phase: Phase) -> bool {\n    matches!(phase, " ++
  String.intercalate " | " ((phases.filter finished).map fun p => "Phase::" ++ p.name) ++ ")\n}\n\n" ++
  "/// A goal is closed once it has work and all of it is finished.\npub fn goal_closed(work: &[Phase]) -> bool {\n    !work.is_empty() && work.iter().all(|phase| finished(*phase))\n}\n\n" ++
  "/// An interpretation stands while the conversation's basis is the one it read and every journal\n/// entry about the work it concerns was recorded before it; times are milliseconds and `None` is\n/// a time that could not be read.\npub fn frame_current(basis: bool, frame: Option<u64>, entries: &[Option<u64>]) -> bool {\n" ++
  "    basis\n        && frame.is_some_and(|recorded| {\n            entries\n                .iter()\n                .all(|entry| entry.is_some_and(|entry| entry < recorded))\n        })\n}\n\n" ++
  shownEnum "Asking" (askings.map Asking.name) ++
  "#[rustfmt::skip]\npub fn asking(answered: bool, superseded: bool, current: bool, mine: bool) -> Asking {\n    match (answered, superseded, current, mine) {\n" ++
  String.join (bools.flatMap fun a => bools.flatMap fun s => bools.flatMap fun c => bools.map fun m =>
    s!"        ({a}, {s}, {c}, {m}) => Asking::{(asking a s c m).name},\n") ++ "    }\n}\n\n" ++
  "/// What a conversation shows as its standing on the board.\n#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub enum Status {\n" ++
  String.join (plain.map fun s => "    " ++ s.name ++ ",\n") ++ "    Work(Phase),\n}\n\n" ++
  "impl Status {\n    pub fn name(self) -> &'static str {\n        match self {\n" ++
  String.join (plain.map fun s => "            Self::" ++ s.name ++ " => \"" ++ snake s.name ++ "\",\n") ++
  "            Self::Work(_) => \"work\",\n        }\n    }\n" ++
  "    /// The words a standing is shown with; work the commander has spoken on is marked as work.\n    #[rustfmt::skip]\n    pub fn label(self, spoken: bool) -> &'static str {\n        match (self, spoken) {\n" ++
  String.join (plain.map fun s => "            (Self::" ++ s.name ++ ", _) => " ++ (Lean.Json.str (s.label false)).compress ++ ",\n") ++
  String.join (phases.flatMap fun p => bools.map fun spoken =>
    s!"            (Self::Work(Phase::{p.name}), {spoken}) => " ++ (Lean.Json.str ((Status.work p).label spoken)).compress ++ ",\n") ++
  "        }\n    }\n}\n\n" ++
  "/// The facts a conversation's standing is read from, for the one looking at it.\npub struct Thread {\n" ++
  "    pub asked: bool,\n    pub consumer: bool,\n    pub outdated: bool,\n    pub framed: bool,\n    pub current: bool,\n    pub raised: Attention,\n" ++
  "    pub published: bool,\n    pub verified: bool,\n    pub phase: Option<Phase>,\n    pub owned: bool,\n    pub commander: bool,\n    pub pending: bool,\n}\n\n" ++
  "/// The words a task's phase is shown with.\n#[rustfmt::skip]\npub fn phase_label(phase: Phase) -> &'static str {\n    match phase {\n" ++
  String.join (phases.map fun p => s!"        Phase::{p.name} => " ++ (Lean.Json.str (phaseLabel p)).compress ++ ",\n") ++ "    }\n}\n\n" ++
  "/// What an interpretation names: its conversation's target, its links, and what that conversation\n/// was interpreted into; `interpretations` pairs a conversation with what was made from it.\n#[rustfmt::skip]\npub fn named(thread: &str, target: Option<&str>, links: &[&str], interpretations: &[(&str, &str)]) -> Vec<String> {\n" ++
  "    target.into_iter()\n        .chain(links.iter().copied())\n        .chain(interpretations.iter().filter(|(of, _)| *of == thread).map(|(_, object)| *object))\n        .map(str::to_owned)\n        .collect()\n}\n\n" ++
  "/// What an interpretation concerns: what it names, each named task's mission, and each named\n/// mission's tasks; `journal` pairs each task with its mission.\n#[rustfmt::skip]\npub fn concerned(names: &[String], journal: &[(&str, &str)]) -> Vec<String> {\n" ++
  "    let touched = |id: &str| names.iter().any(|name| name == id);\n    names.iter().cloned()\n        .chain(journal.iter().filter(|(task, mission)| touched(task) || touched(mission))\n            .flat_map(|(task, mission)| [(*task).to_owned(), (*mission).to_owned()]))\n        .collect()\n}\n\n" ++
  "fn assessing(thread: &Thread) -> bool {\n    thread.phase == Some(Phase::Reported) && thread.consumer\n}\n\n" ++
  "pub fn status(thread: &Thread) -> Status {\n" ++
  "    if thread.asked {\n        return Status::YourDecision;\n    }\n" ++
  "    if assessing(thread) {\n        return Status::YourAssessment;\n    }\n" ++
  "    if thread.outdated {\n        return Status::QuestionStale;\n    }\n" ++
  "    if thread.framed && !thread.current {\n        return Status::NewInput;\n    }\n" ++
  "    if thread.published && !thread.verified {\n        return Status::KnowledgeStale;\n    }\n" ++
  "    if let Some(phase) = thread.phase.filter(|phase| finished(*phase)) {\n        return Status::Work(phase);\n    }\n" ++
  "    if !thread.owned {\n        return Status::NeedsOwner;\n    }\n" ++
  "    if thread.framed {\n        match thread.raised {\n            Attention::Commander if thread.commander => return Status::YourAttention,\n            Attention::Commander => return Status::CommanderAttention,\n            Attention::Main => return Status::MainToResolve,\n            Attention::Owner | Attention::None => (),\n        }\n    }\n" ++
  "    match thread.phase {\n        Some(phase) => Status::Work(phase),\n        None if thread.pending => Status::Awaiting,\n        None => Status::Conversation,\n    }\n}\n\n" ++
  "/// Whether the conversation is counted among those that need the viewer.\npub fn needs_me(thread: &Thread) -> bool {\n" ++
  "    let raised = match thread.raised {\n        Attention::Commander => true,\n        Attention::Owner | Attention::Main | Attention::None => false,\n    };\n    thread.asked || (thread.commander && thread.framed && raised) || assessing(thread)\n}\n\n" ++
  shownEnum "Mark" (marks.map Mark.name) ++
  "/// How a message stands against the counts of messages the adopted knowledge and the latest\n/// interpretation read; `index` is its place in its conversation from zero.\npub fn mark(adopted: Option<u64>, interpreted: Option<u64>, index: u64) -> Mark {\n" ++
  "    if adopted.is_some_and(|count| count <= index) {\n        Mark::Uncovered\n    } else if interpreted.is_some_and(|count| count <= index) {\n        Mark::Recent\n    } else {\n        Mark::Covered\n    }\n}\n\n" ++
  "/// The order standing conditions are listed in; lower comes first.\npub fn urgency(level: Level) -> u8 {\n    match level {\n" ++
  String.join (levels.map fun l => s!"        Level::{l.name} => {urgency l},\n") ++ "    }\n}\n"

open Lean in
def evaluate (item : Json) : Except String Json := do
  let phase (name : String) : Except String Phase :=
    match phases.find? (fun p => p.name.toLower == name) with
    | some p => pure p | none => throw "unknown phase"
  match ← item.getObjValAs? String "rule" with
  | "goal" =>
    let work ← (← item.getObjValAs? (List String) "work").mapM phase
    return toJson (goalClosed work)
  | "frame" =>
    return toJson (frameCurrent (← item.getObjValAs? Bool "basis")
      (← item.getObjValAs? (Option Nat) "frame") (← item.getObjValAs? (List (Option Nat)) "entries"))
  | "concerned" =>
    let pairs (name : String) := item.getObjValAs? (List (String × String)) name
    let names := named (← item.getObjValAs? String "thread") (← item.getObjValAs? (Option String) "target")
      (← item.getObjValAs? (List String) "links") (← pairs "interpretations")
    return toJson (concerned names ((← pairs "journal").map fun (task, mission) => ⟨task, mission⟩))
  | "phase" => return toJson (phaseLabel (← phase (← item.getObjValAs? String "phase")))
  | "asking" =>
    return toJson (snake (asking (← item.getObjValAs? Bool "answered") (← item.getObjValAs? Bool "superseded")
      (← item.getObjValAs? Bool "current") (← item.getObjValAs? Bool "mine")).name)
  | "status" =>
    let raisedName ← item.getObjValAs? String "raised"
    let some raised := raiseds.find? (fun r => r.name.toLower == raisedName) | throw "unknown attention"
    let work ← match ← item.getObjValAs? (Option String) "phase" with
      | some name => some <$> phase name
      | none => pure none
    let flag (name : String) := item.getObjValAs? Bool name
    let thread : Thread := ⟨← flag "asked", ← flag "consumer", ← flag "outdated", ← flag "framed",
      ← flag "current", raised, ← flag "published", ← flag "verified", work, ← flag "owned",
      ← flag "commander", ← flag "pending"⟩
    let shown := status thread
    return Json.mkObj [("state", toJson (snake shown.name)),
      ("phase", match shown with | .work p => toJson p.name.toLower | _ => Json.null),
      ("label", toJson (shown.label false)), ("spoken", toJson (shown.label true)),
      ("needs_me", toJson (needsMe thread))]
  | "mark" =>
    return toJson (snake (mark (← item.getObjValAs? (Option Nat) "adopted")
      (← item.getObjValAs? (Option Nat) "interpreted") (← item.getObjValAs? Nat "index")).name)
  | "urgency" =>
    let name ← item.getObjValAs? String "level"
    let some level := levels.find? (fun l => l.name.toLower == name) | throw "unknown level"
    return toJson (urgency level)
  | _ => throw "unknown board rule"

end AcBoard
