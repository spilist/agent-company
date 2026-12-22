import Board
import Emit
import Workspace
import Delivery.Recipient
import Delivery.Hold
import Landing
import Worker.Observation
import Lean

/-! The company's core concepts in the five elements of Concept Design plus synchronizations.
This file is the single source of the concept map: `docs/Concept Map.md` and the reference list
in `company/concepts_generated.rs` are generated from it by `journalspec generate`. The task
concept's states and actions are computed from `Contract.lean`, and every Lean evidence is a
name literal that must resolve, so a renamed or removed definition stops this file compiling. -/

namespace AcConcepts
open AcJournal

/-- What backs a claim: a Lean name that must resolve, a source file, a design page, or nothing. -/
inductive Evidence where
  | lean (name : Lean.Name)
  | code (path : String)
  | design (path : String)
  /-- A file that awiki does not index, cited by path only. -/
  | file (path : String)
  | unverified

structure Part where
  name : String
  says : String

structure Concept where
  id : String
  /-- The commander's word for it. -/
  name : String
  /-- The names the code and vocabulary use for it. -/
  alias : String
  /-- The id in `docs/Company Vocabulary.yaml`, when that catalogue has one. -/
  vocabulary : Option String
  purpose : String
  state : List Part
  actions : List Part
  principle : String
  evidence : List Evidence

/-- When `source` happens, `target` follows or is constrained; `why` says how. -/
structure Sync where
  id : String
  source : String
  target : String
  why : String
  evidence : Evidence

def phaseSays : Phase → String
  | .ready => "Nobody owns it; a worker may claim it."
  | .running => "One sortie owns it and works."
  | .waiting => "The owner named a blocker and the condition to resume."
  | .reported => "A report awaits the consumer's verdict."
  | .accepted => "The consumer accepted the outcome; nothing remains."
  | .cancelled => "It was withdrawn."

def actionSays : Action → String
  | .claim => "A worker takes a ready task; the sortie generation advances."
  | .report => "The owner delivers evidence for each condition."
  | .wait => "The owner records what blocks it and what permits resuming."
  | .accept => "The consumer accepts, naming a ruled-out counterexample."
  | .reject => "The consumer returns the task to ready and clears the sortie."
  | .cancel => "The task is withdrawn and the sortie cleared."
  | .revise => "The requirements change; the revision advances and the task is ready again."

def taskState : List Part :=
  phases.map (fun p => ⟨"phase " ++ p.name, phaseSays p⟩) ++
  [⟨"revision", "Counts changes of the requirements; a command must name the current one."⟩,
   ⟨"generation", "Counts claims; only the current sortie may report."⟩,
   ⟨"consumer", "The holder of the [judging seat](<../crates/ac-cli/src/workspace/Workspace Contract.md#the-judging-seat>): the actor named in each revision, unless that actor held main, when the current main holds the seat; a main that inherits the seat never judges a report it delivered itself."⟩]

def taskActions : List Part := actions.map fun a => ⟨a.name, actionSays a⟩

def continuationCondition : String :=
  let cases := [(false, false, "no live or unknown cron slot may be on the task"),
                (true, false, "a live slot may be on it and no unknown one"),
                (false, true, "an unknown slot may be on it and no live one"),
                (true, true, "both a live and an unknown slot may be on it")]
  let allowed := cases.filterMap fun (live, unknown, label) =>
    if AcWorker.cronQuiet live unknown then some label else none
  String.intercalate " or " allowed

def missionClosure : String :=
  let status := fun outcome work => if AcBoard.goalClosed outcome work then "closed" else "open"
  "Finished work alone leaves the mission " ++ status none [.accepted, .cancelled] ++
    ". It is " ++ status (some .achieved) [.accepted, .cancelled] ++
    " while a recorded outcome applies and every task is in one of these phases: " ++
    String.intercalate ", " (AcBoard.finishedPhases.map fun p => p.name.toLower) ++
    ". A mission without tasks is " ++ status (some .stopped) [] ++ " once it is recorded as stopped."

def areaExample : String :=
  let lookup := fun claims => (AcBoard.areaOf (some "launch") claims).getD "unplaced"
  "For example, placing the launch goal in correctness gives its work the area " ++
    lookup [("other", "board"), ("launch", "correctness")] ++ ". With only the other goal placed it is " ++ lookup [("other", "board")] ++ "."

/-- Evaluate local amendment numbers, independent of opaque source revisions. -/
def deliveryExamples : String :=
  let cases : List (Option Nat × String) :=
    [(none, "Nothing"), (some 0, "the original"), (some 1, "the latest text")]
  String.intercalate ", " (cases.map fun (held, label) =>
    let result := if !AcDelivery.outstanding held 1 then "nothing due"
      else if AcDelivery.correction held 1 then "correction" else "first delivery"
    label ++ " → " ++ result)

def concepts : List Concept := [
  { id := "mission", name := "Mission", alias := "goal, mission", vocabulary := none,
    purpose := "Give one consumer outcome a finish even when tasks in several repositories contribute."
    state := [⟨"revision", "The current statement of the goal."⟩,
      ⟨"work", "The tasks belonging to this mission and their phases."⟩,
      ⟨"outcome", "A manager's record that the reviewed work achieved the goal or that it was stopped."⟩]
    actions := [⟨"group", "Keep contributions to the same outcome under one goal."⟩,
      ⟨"conclude", "Record achieved or stopped with evidence against the exact finished work."⟩,
      ⟨"check", "Recompute closure from the recorded outcome and all current task phases."⟩]
    principle := missionClosure ++ " The [roadmap](Roadmap.md) asks us to count the outcome once across repositories. This is a planning rule."
    evidence := [.lean ``AcBoard.goalClosed, .lean ``AcBoard.finishedPhases,
      .lean ``AcBoard.a_goal_closes_exactly_when_an_outcome_is_recorded_and_met_and_dropped_account_for_all_its_work,
      .code "crates/ac-cli/src/workspace/board/mod.rs"] },
  { id := "area", name := "Area", alias := "area, goal placement", vocabulary := none,
    purpose := "Keep responsibility for a product concern visible across successive missions."
    state := [⟨"standard", "What good means for this concern and what evidence shows its current quality."⟩,
      ⟨"placements", "The goals assigned to the area."⟩]
    actions := [⟨"place", "Use the first matching question in the [area catalogue](Areas.yaml) to choose one area for a goal."⟩,
      ⟨"lookup", "Read the recorded placement through the goal. Work without a goal has no area."⟩]
    principle := "The area persists after its missions close. " ++ areaExample
    evidence := [.lean ``AcBoard.areaOf, .lean ``AcBoard.a_conversation_outside_a_goal_has_no_area,
      .lean ``AcBoard.no_area_is_found_where_no_goal_names_one, .design "docs/design/Areas.md"] },
  { id := "task", name := "Task", alias := "work, sortie, claim", vocabulary := some "work",
    purpose := "Let one worker at a time advance a bounded contribution to a mission until a consumer accepts it."
    state := taskState
    actions := taskActions
    principle := "A worker claims a ready task and reports evidence for each condition; the consumer accepts it, or rejects it and the task is ready for another claim."
    evidence := [.lean ``AcJournal.Action.rule, .lean ``AcJournal.step, .lean ``AcJournal.tokensMatch,
      .code "crates/ac-cli/src/journal/spec/Contract.lean"] },
  { id := "report", name := "Report", alias := "report", vocabulary := some "report",
    purpose := "Let the consumer judge a sortie from evidence instead of from the worker's claim."
    state := [⟨"sortie", "The generation that produced it."⟩,
      ⟨"commit", "The full commit of repository work, absent for workspace work."⟩,
      ⟨"evidence", "One reference and observation per condition, none blank."⟩,
      ⟨"gate", "Whether the full check passed, failed or did not run."⟩]
    actions := [⟨"report", "Deliver or replace the report; a reported task accepts another report."⟩]
    principle := "A report without evidence is refused, and the verdict can name only the latest report of the current sortie."
    evidence := [.lean ``AcJournal.Guard.evidence, .lean ``AcJournal.Guard.report,
      .lean ``AcJournal.Action.report] },
  { id := "verdict", name := "Verdict", alias := "assessment, acceptance", vocabulary := some "acceptance",
    purpose := "Establish completion only through the judgment of the holder of the [judging seat](<Landing.md>), as the [Workspace Contract](<../crates/ac-cli/src/workspace/Workspace Contract.md#the-judging-seat>) defines it."
    state := [⟨"consumer", "The consumer named on the task revision, who judges unless the judging seat rule says otherwise."⟩,
      ⟨"counterexample", "A wrong result that could still pass, and what ruled it out."⟩,
      ⟨"verdict", "Accepted, or rejected with a summary of what stays unmet."⟩]
    actions := [⟨"accept", "Complete the task, naming a counterexample and what ruled it out."⟩,
      ⟨"reject", "Return the task to ready."⟩]
    principle := "A report, a merge or a green check never completes a task; only an accept that names the latest report and a ruled-out counterexample does."
    evidence := [.lean ``AcJournal.Guard.consumer, .lean ``AcJournal.Guard.counterexample,
      .lean ``AcJournal.counterexamplesCovered, .lean ``AcJournal.each_counterexample_is_addressed] },
  { id := "landing", name := "Landing", alias := "queue, merge, install", vocabulary := none,
    purpose := "Publish a verified commit to main so that what is merged is what was tested, and install only what the decisions allow."
    state := [⟨"reported head", "The commit a report names."⟩,
      ⟨"tested merge", "The merge of that head and the base that CI ran on."⟩,
      ⟨"CI result", "Success, failure or still running."⟩,
      ⟨"install decision", "Commander and main choices, and any hold or unsettled question."⟩]
    actions := [⟨"queue", "A worker pushes its handoff ref and reports; the queue owns publication."⟩,
      ⟨"merge", "The merged commit counts only when it is the tested one and CI succeeded."⟩,
      ⟨"install", "Install waits for the decisions the change needs."⟩]
    principle := "A report names its head; CI tests the merge of that head and the base; the merge counts only when it is the tested merge; installation waits for any required decision."
    evidence := [.lean ``AcLanding.headMatches, .lean ``AcLanding.currentTest,
      .lean ``AcLanding.mergeProven, .lean ``AcLanding.installClear,
      .design "docs/Landing.md"] },
  { id := "wake", name := "Cron wake", alias := "wake, cron, seat", vocabulary := none,
    purpose := "Advance the team without a controller assigning work: a timer checks for work."
    state := [⟨"wake lock", "Serializes wakes on one machine."⟩,
      ⟨"slot", "A claimed work copy. Even after process exit, dirty or unreachable work can keep it held."⟩,
      ⟨"task choice", "Eligible stopped work owned by the session takes priority over ready work."⟩,
      ⟨"CLI rotation", "Which installed CLI runs next."⟩]
    actions := [⟨"reconcile", "Check abandoned slots and record why any stay held."⟩,
      ⟨"select", "Look for eligible work."⟩,
      ⟨"run", "Run the next CLI non-interactively in one slot."⟩,
      ⟨"release", "Attempt safe slot cleanup and return eligible conversation routes."⟩]
    principle := "After checking slots, a wake can resume owned stopped work only when " ++
      continuationCondition ++ ". Otherwise it considers only ready work. With no eligible work it starts nothing. A wake can start at most one CLI."
    evidence := [.lean ``AcWorker.cronQuiet, .lean ``AcWorker.cronCovers, .code "crates/ac-cli/src/workspace/worker/cron.rs",
      .code "crates/ac-cli/src/workspace/worker/cron_recovery.rs",
      .code "crates/ac-cli/src/workspace/worker/cron_work.rs",
      .design "docs/design/Cron Wake.md"] },
  { id := "session", name := "Session", alias := "registered session", vocabulary := some "session",
    purpose := "Give one CLI context an identity for receiving messages and acting on delegated work."
    state := [⟨"identity", "The registered provider session and its host."⟩,
      ⟨"receiver", "Evidence of which running context can receive input."⟩]
    actions := [⟨"register", "Record the session identity."⟩,
      ⟨"resume", "Check the receiver and recover pending work from original records."⟩,
      ⟨"act", "Request an operation under the applicable grant or commission."⟩]
    principle := "Ending a session leaves shared work and conversation history intact. A local checkpoint helps locate originals. Recovery after arbitrary interruption and sustained operation remain unverified."
    evidence := [.lean ``AcWorkspace.Action.register, .design "docs/Operating Coverage.md"] },
  { id := "relief", name := "Relief", alias := "main, commission, binding generation", vocabulary := some "main",
    purpose := "Replace the operations officer while preserving the main role, unit memory and scope of each order."
    state := [⟨"commission", "The delegated scope, capabilities and enrolled sessions."⟩,
      ⟨"binding", "The current holder and generation."⟩,
      ⟨"memory", "The stable main conversation retains orders, pending messages and exact receipts."⟩]
    actions := [⟨"bind", "Select an enrolled successor at the expected generation and advance the generation."⟩,
      ⟨"inherit", "Read outstanding orders and messages on the existing main route."⟩]
    principle := "Binding changes who may exercise the commission. It cannot widen an order or confer new capabilities. Delivery can remain pending after authority transfers."
    evidence := [.lean ``AcWorkspace.Action.bind, .lean ``AcWorkspace.replaced_binding_denied,
      .lean ``AcWorkspace.a_commission_holds_exactly_for_a_grant_at_the_current_generation_of_an_enrolled_session,
      .design "docs/design/Relief.md"] },
  { id := "memory", name := "Correction across channels", alias := "record_statement, relay, amendment", vocabulary := none,
    purpose := "Let someone ask in Grok Bot, correct the request on the web board and find the result in Grok Bot after a change of officer."
    state := [⟨"source", "AC keeps the original words and their provenance. A dedicated relay identifies the conversation, event and opaque revision. A session quote remains unverified and grants no authority."⟩,
      ⟨"request", "The intended shared view keeps the latest interpretation, expected effect and remaining difference beside the original and links the result to evidence."⟩,
      ⟨"receiver", "For local amendment 1, what the receiver holds determines what is due. " ++ deliveryExamples ++ "."⟩]
    actions := [⟨"relay", "The dedicated Grok Bot bridge requests a reply from main on the connected main thread. Only the original relay session can amend that event, naming its current revision as the predecessor."⟩,
      ⟨"correct", "On the web, authors can amend their own messages. A web correction to a relay authored by another session is a separate follow-up."⟩,
      ⟨"deliver", "Select the latest outstanding text for the receiver. Delivery alone cannot show that a member read it or changed the result."⟩,
      ⟨"return", "The dedicated evidence query returns the session’s relays in the configured conversation and outcomes for each current digest. A separate web follow-up does not revise the relay or automatically appear as its outcome."⟩]
    principle := "When the requested edition changes, the successor should see the correction before reporting and the requester should be able to check the edition received. The link from a separate web correction to the original relay and its corrected result in Grok Bot is missing. The live round trip remains unverified."
    evidence := [.lean ``AcDelivery.outstanding, .lean ``AcDelivery.correction,
      .lean ``AcDelivery.a_correction_stays_owed_after_acknowledging_an_earlier_text,
      .code "web/src/Conversation.svelte", .code "crates/ac-cli/src/workspace/mcp.rs",
      .code "crates/ac-cli/src/workspace/owed_messages.rs",
      .code "crates/ac-cli/src/workspace/delivery/store/selection.rs",
      .code "crates/ac-cli/src/workspace/delivery/unread.rs", .design "docs/Roadmap.md"] },
  { id := "replay", name := "Request replay", alias := "workspace_requests, replay", vocabulary := none,
    purpose := "Recover a lost AC reply without applying the same workspace command twice."
    state := [⟨"key", "The relay key binds the thread and tool to the source conversation, event and revision."⟩,
      ⟨"receipt", "AC stores the encoded request and its result under the request key."⟩]
    actions := [⟨"retry", "Reuse the key and identical request to recover the stored receipt. A new source revision has a different key."⟩,
      ⟨"refuse", "Refuse changed relay input under a used key. Only a question can replay changed bytes when request fields match and command differences are confined to basis and supersedes."⟩]
    principle := "A retry can recover one recorded correction. A workspace receipt alone cannot establish that an external product change happened exactly once."
    evidence := [.lean ``AcWorkspace.replays, .lean ``AcWorkspace.a_changed_decision_never_replays,
      .code "crates/ac-cli/src/workspace/store/replay.rs"] },
  { id := "conversation", name := "Conversation", alias := "thread, comment, inbox", vocabulary := some "thread",
    purpose := "Keep the original messages on a stable target so a summary never replaces or hides what was said."
    state := [⟨"target", "A task, mission, session or main role."⟩,
      ⟨"messages", "Authored, ordered, with each amendment's digest."⟩,
      ⟨"route", "The session that currently holds the thread."⟩,
      ⟨"acknowledgement", "A reader's record of the exact version it read."⟩]
    actions := [⟨"comment", "Add a message."⟩,
      ⟨"amend", "Only the author changes a message, which changes its digest."⟩,
      ⟨"assign", "Route the thread to a session."⟩,
      ⟨"return", "Give a route back, unless a later assignment replaced it."⟩,
      ⟨"acknowledge", "Record that a version was read."⟩]
    principle := "A message is recorded once on its thread; a reader acknowledges the exact version it read, and an amendment must be read again."
    evidence := [.lean ``AcWorkspace.Action.comment, .lean ``AcWorkspace.Action.amend,
      .lean ``AcWorkspace.Action.assign, .lean ``AcWorkspace.Action.returnThread,
      .lean ``AcWorkspace.Action.acknowledge,
      .lean ``AcWorkspace.only_its_author_amends_a_message,
      .lean ``AcWorkspace.return_never_overrides_a_changed_route] }]

-- Probe the emitted decisions independently of the names cited below.
#guard !AcWorkspace.commissioned true false true false true true
#guard !AcWorkspace.commissioned true true true false false true
#guard !AcDelivery.incoming true false true && AcDelivery.incoming true false false

def syncs : List Sync := [
  ⟨"accepted-work", "task.accept", "mission.check",
    "Accepted work contributes to closure alongside any dropped work.", .lean ``AcBoard.goalClosed⟩,
  ⟨"dropped-work", "task.cancel", "mission.check",
    "A cancellation can close the mission when it finishes the last outstanding task.", .lean ``AcBoard.finished⟩,
  ⟨"goal-placement", "mission.group", "area.lookup",
    "A task inherits its goal’s recorded area. Missing placement stays visible.", .lean ``AcBoard.areaOf⟩,
  ⟨"lasting-area", "mission.check", "area.place",
    "Closing a mission leaves its area available for future goals.", .design "docs/design/Areas.md"⟩,
  ⟨"binding-fences", "relief.bind", "session.act",
    "Only a current binding can exercise the commission within its delegated scope.",
    .lean ``AcWorkspace.commissioned⟩,
  ⟨"main-route-follows", "relief.bind", "conversation.assign",
    "Binding reroutes every conversation that follows main to the new holder and advances its route generation. Existing sorties keep their owners.",
    .file "crates/ac-cli/src/workspace/lifecycle.rs"⟩,
  ⟨"reply-survives", "conversation.comment", "relief.inherit",
    "On a main route a valid reply still counts after relief because the author held main when writing it.",
    .lean ``AcDelivery.responder_exactly⟩,
  ⟨"receipts-survive", "conversation.acknowledge", "relief.inherit",
    "On main duty an exact receipt keeps that version in history without presenting it again as incoming.",
    .lean ``AcDelivery.incoming_exactly⟩,
  ⟨"report-names-latest", "report.report", "verdict.accept",
    "A verdict must name the latest delivered report of the current sortie.",
    .lean ``AcJournal.Guard.report⟩,
  ⟨"accept-completes", "verdict.accept", "task.accept",
    "Accepting moves a reported task to accepted; no other path completes it.",
    .lean ``AcJournal.Action.rule⟩,
  ⟨"reject-reopens", "verdict.reject", "task.claim",
    "Rejecting returns the task to ready and clears the sortie, so the next claim starts a new generation.",
    .lean ``AcJournal.Action.rule⟩,
  ⟨"revision-voids-report", "task.revise", "verdict.accept",
    "A command naming an older revision or generation is refused.",
    .lean ``AcJournal.tokensMatch⟩,
  ⟨"report-names-head", "report.report", "landing.merge",
    "The report pins the source commit; the queue merges a verified integration commit built from that commit and the current base, and checks its head and tested tree.",
    .lean ``AcLanding.headMatches⟩,
  ⟨"install-asks", "landing.install", "conversation.comment",
    "A change that needs a choice is not clear to install until the commander or main has chosen on the conversation.",
    .lean ``AcLanding.installClear⟩,
  ⟨"wake-claims", "wake.run", "task.claim",
    "For new work the woken CLI claims through the journal, which allows a claim only from ready, so a second claim of a taken task is refused.",
    .lean ``AcJournal.Action.rule⟩,
  ⟨"merge-never-completes", "landing.merge", "verdict.accept",
    "A merge or green CI is not an input of accept; only the verdict of the holder of the [judging seat](<../crates/ac-cli/src/workspace/Workspace Contract.md#the-judging-seat>) completes the task.",
    .lean ``AcJournal.Action.rule⟩,
  ⟨"wake-returns-route", "wake.release", "conversation.return",
    "After a turn the wake tries to return each task conversation still routed to the standing session, unless its task is running or waiting.",
    .design "docs/design/Cron Wake.md"⟩,
  ⟨"message-wakes", "conversation.comment", "wake.select",
    "A new or amended unread message lets a waiting task be considered when the wake permits continuation.",
    .design "docs/design/Cron Wake.md"⟩,
  ⟨"relay-enters-thread", "memory.relay", "conversation.comment",
    "A new dedicated relay posts a reply request. AC includes requested peer replies in main’s obligations.",
    .file "crates/ac-cli/src/workspace/owed_messages.rs"⟩,
  ⟨"web-follow-up", "memory.correct", "conversation.comment",
    "A different author posts a new message because only the author can amend the original.",
    .lean ``AcWorkspace.only_its_author_amends_a_message⟩,
  ⟨"missing-return-link", "memory.correct", "memory.return",
    "AC still needs to connect the web follow-up to the original relay so Grok Bot can retrieve the corrected result.",
    .unverified⟩,
  ⟨"amendment-reaches-receiver", "conversation.amend", "memory.deliver",
    "A receiver holding older text is due a correction. A receiver holding nothing is due the latest text as its first delivery.",
    .lean ``AcDelivery.a_correction_goes_exactly_to_a_receiver_that_holds_an_older_text⟩,
  ⟨"retry-after-loss", "memory.relay", "replay.retry",
    "After a lost reply, identical input under the same key returns the receipt without another post.",
    .file "crates/ac-cli/src/workspace/store/replay.rs"⟩,
  ⟨"correction-changes-result", "memory.correct", "report.report",
    "Even if main was busy, the member should check the corrected request and report the remaining difference.",
    .unverified⟩,
  ⟨"one-effect", "replay.retry", "memory.return",
    "The web board and Grok Bot should point to one request and one authorized effect with the original evidence.",
    .unverified⟩,
  ⟨"ack-before-report", "conversation.acknowledge", "report.report",
    "The workspace refuses a report until each selected main or commander text is acknowledged, as the member skill states.",
    .file ".agents/skills/member/SKILL.md"⟩]

def Evidence.text : Evidence → String
  | .lean n => "Lean `" ++ n.toString ++ "`"
  | .code p => "Code [" ++ p ++ "](<../" ++ p ++ ">)"
  | .design p => "Design [" ++ p ++ "](<../" ++ p ++ ">)"
  | .file p => "File `" ++ p ++ "`"
  | .unverified => "Intended, not verified"

/-- Whether the concept cites any Lean name, which the map shades. -/
def Concept.leanNamed (c : Concept) : Bool :=
  c.evidence.any fun | .lean _ => true | _ => false

/-- A reference `concept.action` names a declared concept and one of its actions. -/
def resolves (ref : String) : Bool :=
  match ref.splitOn "." with
  | [c, a] => concepts.any fun k => k.id == c && k.actions.any fun p => p.name.toLower == a
  | _ => false

#guard syncs.all fun s => resolves s.source && resolves s.target
#guard concepts.all fun c => !c.state.isEmpty && !c.actions.isEmpty && !c.purpose.isEmpty && !c.principle.isEmpty

def node (ref : String) : String := (ref.splitOn ".").headD ref

def mermaid : String :=
  "flowchart TD\n" ++
  String.join (concepts.map fun c =>
    "    " ++ c.id ++ "[\"" ++ c.name ++ "\"]:::" ++ (if c.leanNamed then "named" else "prose") ++ "\n") ++
  String.join (syncs.map fun s =>
    "    " ++ node s.source ++ " -->|\"" ++ s.id ++ "\"| " ++ node s.target ++ "\n") ++
  "    classDef named fill:#d8f0dc,stroke:#2f7d3f\n" ++
  "    classDef prose fill:#eeeeee,stroke:#777777\n"

/-- Rules open to this many phases or more are listed under the diagram instead of drawn. -/
def broad : Nat := 4

/-- The phase changes the journal allows, read from its rules rather than retyped. -/
def phaseMermaid : String :=
  "stateDiagram-v2\n    [*] --> ready\n" ++
  String.join ((rules.filter (·.phases.length < broad)).map fun r =>
    String.join (r.phases.map fun p =>
      "    " ++ p.name.toLower ++ " --> " ++ r.into.name.toLower ++ " : " ++ r.action.name.toLower ++ "\n"))

/-- The broad rules, said in words so the diagram stays readable. -/
def broadText : String :=
  String.join ((rules.filter (·.phases.length ≥ broad)).map fun r =>
    "- " ++ r.action.name ++ " moves a task from " ++ String.intercalate ", " (r.phases.map fun p => p.name.toLower) ++
    " to " ++ r.into.name.toLower ++ ".\n")

def parts (items : List Part) : String :=
  String.join (items.map fun p => "- " ++ p.name ++ ": " ++ p.says ++ "\n")

def conceptText (c : Concept) : String :=
  "## " ++ c.name ++ "\n\n" ++
  "Purpose: " ++ c.purpose ++ "\n" ++
  "Code names: " ++ c.alias ++ ".\n" ++
  (match c.vocabulary with
    | some v => "Vocabulary entry: `" ++ v ++ "` in the [company vocabulary](<Company Vocabulary.yaml>).\n"
    | none => "Vocabulary entry: none yet.\n") ++
  (if c.leanNamed then "Status: cites Lean names that resolve.\n" else "Status: described; cites no Lean definition.\n") ++
  "\n### State\n\n" ++ parts c.state ++
  "\n### Actions\n\n" ++ parts c.actions ++
  "\n### Operational principle\n\n" ++ c.principle ++ "\n" ++
  "\n### Evidence\n\n" ++ String.join (c.evidence.map fun e => "- " ++ e.text ++ "\n") ++ "\n"

/-- Only a Lean name is resolved by the compiler, and even then it need not state the sync. -/
def Evidence.status : Evidence → String
  | .lean _ => "Lean name resolves"
  | .unverified => "intended, unverified"
  | _ => "cited, unchecked"

def syncText (s : Sync) : String :=
  "| " ++ s.id ++ " | " ++ s.source ++ " | " ++ s.target ++ " | " ++ s.why ++ " | " ++ s.evidence.text ++ " | " ++ s.evidence.status ++ " |\n"

def mapSource : String :=
  "The concept map shows what the company's core concepts are, what each one owns and how they depend on each other.\n" ++
  "It is generated from [Concepts.lean](../crates/ac-cli/src/journal/spec/Concepts.lean), so edit that file and run `cargo xtask generate`; a hand edit fails the generated-file check.\n" ++
  "Green concepts cite Lean definitions whose names the compiler resolves, which shows the names exist and does not prove the described behavior; grey concepts cite no Lean definition.\n" ++
  "An arrow is a synchronization: when its source action happens, its target is constrained or follows.\n" ++
  "The last column of the synchronization table says how far each arrow is checked.\n\n" ++
  "Computed from Lean: the task phases, actions and transitions, which come from Contract.lean, the mission closure examples and terminal phases from Board/Work.lean, the area lookup examples from Board.lean, the Cron wake continuation condition from Worker/Observation.lean, the receiver examples from Delivery/Hold.lean, and the list of cited names.\n" ++
  "Written by hand: the remaining principle text, purposes and synchronization sentences, and the remaining state and action descriptions, which are not checked against code.\n" ++
  "Not covered yet: the product apps, and vocabulary entries for mission, area, landing and cron wake.\n\n" ++
  "## Map\n\n```mermaid\n" ++ mermaid ++ "```\n\n" ++
  "## Task phases\n\nThe transitions are read from [Contract.lean](../crates/ac-cli/src/journal/spec/Contract.lean), not retyped.\n\n```mermaid\n" ++ phaseMermaid ++ "```\n\n" ++
  "Rules open from many phases are not drawn:\n\n" ++ broadText ++ "\n" ++
  "## Synchronizations\n\n| Name | When | Then | Meaning | Evidence | Status |\n|---|---|---|---|---|---|\n" ++
  String.join (syncs.map syncText) ++ "\n" ++
  String.join (concepts.map conceptText)

def files : List (String × String) :=
  concepts.flatMap (fun c => c.evidence.filterMap fun
    | .code p => some (c.id, p)
    | .design p => some (c.id, p)
    | _ => none) ++
  syncs.filterMap fun s => match s.evidence with
    | .design p => some (s.id, p)
    | .file p => some (s.id, p)
    | _ => none

def conceptsRust : String :=
  "// Generated from journal/spec/Concepts.lean.\n#[rustfmt::skip]\n" ++
  "pub const VOCABULARY: &[(&str, &str)] = &[" ++
  String.intercalate ", " (concepts.filterMap fun c => c.vocabulary.map fun v => "(\"" ++ c.id ++ "\", \"" ++ v ++ "\")") ++ "];\n" ++
  "#[rustfmt::skip]\n" ++
  "pub const FILES: &[(&str, &str)] = &[" ++
  String.intercalate ", " (files.map fun (k, p) => "(\"" ++ k ++ "\", \"" ++ p ++ "\")") ++ "];\n"

end AcConcepts
