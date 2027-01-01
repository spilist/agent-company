import Board
import Emit
import Workspace
import Delivery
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
  /-- Ids of the concepts it directly cannot do without here, each with a person's one-line reason. -/
  needs : List Part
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
  | .resume => "A worker takes a waiting task once all recorded prerequisites are accepted with the requirements, consumer and mission revision they had when named. The sortie generation advances."
  | .report => "The owner delivers evidence, asked for each condition."
  | .wait => "The owner records what blocks it and what permits resuming."
  | .handback => "The owner lays hands off without a recorded counterpart; the task is ready and its route open for another member."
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

def listed (names : List String) : String := if names.isEmpty then "none" else String.intercalate ", " names

def phaseNames (chosen : List Phase) : String := listed (chosen.map (·.name.toLower))

def phasesWhere (rule : Bool → Bool → Bool) : String :=
  phaseNames (phases.filter fun p => rule (p == .running) (p == .waiting))

def choices (cases : List (Bool × String)) : String :=
  String.intercalate " or " (cases.filterMap fun (allowed, label) => if allowed then some label else none)

/-- Which findings of `a` and `b` the rule allows. -/
def allowing (rule : Bool → Bool → Bool) (a b : String) : String :=
  choices [(rule false false, "neither " ++ a ++ " nor " ++ b), (rule true false, "only " ++ a),
    (rule false true, "only " ++ b), (rule true true, "both " ++ a ++ " and " ++ b)]

def missionClosure : String :=
  let status := fun outcome work => if AcJournal.goalClosed outcome work then "closed" else "open"
  "Finished work alone leaves the mission " ++ status none [.accepted, .cancelled] ++ ". It is " ++ status (some .achieved) [.accepted, .cancelled] ++
    " while a recorded outcome applies and every task is in one of these phases: " ++
    phaseNames AcBoard.finishedPhases ++
    ". A mission without tasks is " ++ status (some .stopped) [] ++ " once it is recorded as stopped."

def areaExample : String :=
  let lookup := fun claims => (AcBoard.areaOf (some "launch") claims).getD "unplaced"
  "For example, placing the launch goal in correctness gives its work the area " ++
    lookup [("other", "board"), ("launch", "correctness")] ++ ". With only the other goal placed it is " ++ lookup [("other", "board")] ++ "."

/-- Evaluate local amendment numbers, independent of opaque source revisions. -/
def deliveryExamples : String :=
  listed ([(none, "Nothing"), (some 0, "the original"), (some 1, "the latest text")].map fun (held, label) =>
    label ++ " → " ++ if !AcDelivery.outstanding held 1 then "nothing due"
      else if AcDelivery.correction held 1 then "correction" else "first delivery")

def concepts : List Concept := [
  { id := "mission", name := "Mission", alias := "goal, mission", vocabulary := some "goal",
    purpose := "Give one consumer outcome a finish even when tasks in several repositories contribute."
    needs := []
    state := [⟨"revision", "The current statement of the goal."⟩,
      ⟨"work", "The tasks belonging to this mission and their phases."⟩, ⟨"outcome", "A manager's record that the reviewed work achieved the goal or that it was stopped."⟩]
    actions := [⟨"group", "Keep contributions to the same outcome under one goal."⟩,
      ⟨"conclude", "Record achieved or stopped with evidence against the exact finished work."⟩, ⟨"check", "Recompute closure from the recorded outcome and all current task phases."⟩]
    principle := missionClosure ++ " The [roadmap](Roadmap.md) asks us to count the outcome once across repositories. This is a planning rule."
    evidence := [.lean ``AcJournal.goalClosed, .lean ``AcBoard.finishedPhases,
      .lean ``AcBoard.a_goal_closes_exactly_when_an_outcome_is_recorded_and_met_and_dropped_account_for_all_its_work,
      .code "crates/ac-board/src/board/mod.rs"] },
  { id := "area", name := "Area", alias := "area, goal placement", vocabulary := none,
    purpose := "Keep responsibility for a product concern visible across successive missions."
    needs := [⟨"mission", "An area is read through the goals placed in it; with no goals it sorts nothing."⟩]
    state := [⟨"standard", "What good means for this concern and what evidence shows its current quality."⟩,
      ⟨"placements", "The goals assigned to the area."⟩]
    actions := [⟨"place", "Use the first matching question in the [area catalogue](Areas.yaml) to choose one area for a goal."⟩,
      ⟨"lookup", "Read the recorded placement through the goal. Work whose goal has no placement has no area."⟩]
    principle := "The area persists after its missions close. " ++ areaExample
    evidence := [.lean ``AcBoard.areaOf, .lean ``AcBoard.a_conversation_outside_a_goal_has_no_area,
      .lean ``AcBoard.no_area_is_found_where_no_goal_names_one, .design "docs/design/Areas.md"] },
  { id := "task", name := "Task", alias := "work, sortie, claim", vocabulary := some "work",
    purpose := "Let one worker at a time advance a bounded contribution to a mission until a consumer accepts it."
    needs := [⟨"mission", "Every task here is a contribution to a recorded goal, and its changes name that goal’s revision."⟩]
    state := taskState
    actions := taskActions
    principle := "A worker claims a ready task and reports evidence; the consumer accepts it, or rejects it and the task is ready for another claim."
    evidence := [.lean ``AcJournal.Action.rule, .lean ``AcJournal.step, .lean ``AcJournal.tokensMatch,
      .code "crates/ac-journal/src/journal/spec/Contract.lean"] },
  { id := "report", name := "Report", alias := "report", vocabulary := some "report",
    purpose := "Let the consumer judge a sortie from evidence instead of from the worker's claim."
    needs := [⟨"task", "A report is the evidence for one sortie of a task."⟩]
    state := [⟨"sortie", "The generation that produced it."⟩,
      ⟨"commit", "The full commit of repository work, absent for workspace work."⟩,
      ⟨"evidence", "At least one reference and observation, none blank. Workers are asked to cover each condition; the journal does not count them."⟩,
      ⟨"gate", "Whether the full check passed, failed or did not run."⟩]
    actions := [⟨"report", "Deliver or replace the report; a reported task accepts another report."⟩]
    principle := "A report without evidence is refused, and the verdict can name only the latest report of the current sortie."
    evidence := [.lean ``AcJournal.Guard.evidence, .lean ``AcJournal.Guard.report,
      .lean ``AcJournal.Action.report] },
  { id := "verdict", name := "Verdict", alias := "assessment, acceptance", vocabulary := some "acceptance",
    purpose := "Establish completion only through the judgment of the holder of the [judging seat](<Landing.md>), as the [Workspace Contract](<../crates/ac-cli/src/workspace/Workspace Contract.md#the-judging-seat>) defines it."
    needs := [⟨"report", "A verdict judges a delivered report; with none there is nothing to accept or reject."⟩]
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
    needs := [⟨"report", "It publishes the commit that a report names."⟩,
      ⟨"conversation", "Every landing needs main’s review decision, recorded as a conversation comment; any install choice is recorded there too."⟩]
    state := [⟨"reported head", "The commit a report names."⟩,
      ⟨"tested merge", "The merge of that head and the base that CI ran on."⟩,
      ⟨"CI result", "Success, failure or still running."⟩,
      ⟨"install decision", "Commander and main choices, and any hold or unsettled question."⟩]
    actions := [⟨"queue", "With the automatic queue on, a worker pushes its handoff ref and reports, and the queue owns publication. With it off, the worker publishes its own pull request."⟩,
      ⟨"merge", "The merged commit counts only when it is the tested one and CI succeeded."⟩,
      ⟨"install", "Install waits for the decisions the change needs."⟩]
    principle := "A report names its head; CI tests the merge of that head and the base; the merge counts only when it is the tested merge; installation waits for any required decision."
    evidence := [.lean ``AcLanding.currentTest,
      .lean ``AcLanding.installClear,
      .design "docs/Landing.md"] },
  { id := "wake", name := "Cron wake", alias := "wake, cron, seat", vocabulary := none,
    purpose := "Advance the team without a controller assigning work: a timer checks for work."
    needs := [⟨"task", "A wake looks for tasks that can move."⟩,
      ⟨"session", "The CLI it starts works as the machine’s registered standing session."⟩]
    state := [⟨"wake lock", "Serializes slot checks, task choice, launch and settlement on one machine. Started turns can overlap."⟩,
      ⟨"slot", "A claimed work copy. Even after process exit, dirty or unreachable work can keep it held."⟩,
      ⟨"task choice", "Eligible stopped work owned by the session takes priority. Ready tasks and released waits follow, in the order the board also uses."⟩,
      ⟨"CLI rotation", "Which installed CLI without a recorded usage limit runs next."⟩]
    actions := [⟨"reconcile", "Check abandoned slots and record why any stay held."⟩,
      ⟨"select", "Look for eligible work. With none left that a live turn does not cover, and no ready work withheld, a wake with the right to create may open one uncovered condition of a finished goal as a ready task."⟩,
      ⟨"run", "Run the next CLI non-interactively in one slot."⟩,
      ⟨"release", "Attempt safe slot cleanup and return eligible conversation routes."⟩]
    principle :=
      "A wake can continue owned stopped work only when it finds " ++ allowing AcWorker.cronQuiet "a live slot" "an unknown slot" ++
      " that may be on the task. It may launch when " ++
      choices [(AcWorker.cronAdmit 1 0 1, "such work exists"), (AcWorker.cronAdmit 0 2 1, "takeable tasks outnumber pending launches"),
        (AcWorker.cronAdmit 0 1 1, "pending launches match the takeable tasks")] ++
      ", and starts at most one CLI. After launch it keeps the lock while it finds " ++
      allowing AcWorker.cronHold "a registered process group" "a passed deadline" ++ ". It tries to release a slot when it finds " ++
      allowing AcWorker.cronRelease "a busy process group" "a busy work tree" ++ "; a failed observation keeps the slot held."
    evidence := [.lean ``AcWorker.cronQuiet, .lean ``AcWorker.cronCovers, .lean ``AcWorker.cronAdmit,
      .lean ``AcWorker.cronHold, .lean ``AcWorker.cronRelease, .lean ``AcBoard.selectionRank, .code "crates/ac-worker/src/worker/cron.rs",
      .code "crates/ac-worker/src/worker/cron_recovery.rs",
      .code "crates/ac-worker/src/worker/cron_work.rs",
      .design "docs/design/Cron Wake.md"] },
  { id := "session", name := "Session", alias := "registered session", vocabulary := some "session",
    purpose := "Give one CLI context an identity for receiving messages and acting on delegated work."
    needs := [⟨"conversation", "The identity is for receiving messages, which conversations hold."⟩]
    state := [⟨"identity", "The registered provider session and its host."⟩,
      ⟨"receiver", "Evidence of which running context can receive input."⟩]
    actions := [⟨"register", "Record the session identity."⟩,
      ⟨"resume", "Check the receiver and recover pending work from original records."⟩,
      ⟨"act", "Request an operation under the applicable grant or commission."⟩]
    principle := "Ending a session leaves shared work and conversation history intact. A local checkpoint helps locate originals. Recovery after arbitrary interruption and sustained operation remain unverified."
    evidence := [.lean ``AcWorkspace.Action.register, .design "docs/Operating Coverage.md"] },
  { id := "relief", name := "Relief", alias := "main, commission, binding generation", vocabulary := some "main",
    purpose := "Replace the operations officer while preserving the main role, unit memory and scope of each order."
    needs := [⟨"session", "The main role passes from one registered session to another."⟩]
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
    needs := [⟨"session", "What is due depends on the text a session already holds. Relief extends this to a successor, but it works with one fixed main."⟩]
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
      .code "web/src/threads/Conversation.svelte", .code "crates/ac-cli/src/workspace/mcp.rs",
      .code "crates/ac-threads/src/threads/owed_messages.rs",
      .code "crates/ac-delivery/src/delivery/store/selection.rs",
      .code "crates/ac-delivery/src/delivery/unread.rs", .design "docs/Roadmap.md"] },
  { id := "replay", name := "Request replay", alias := "workspace_requests, replay", vocabulary := none,
    purpose := "Recover a lost AC reply without applying the same workspace command twice."
    needs := []
    state := [⟨"key", "Chosen by the caller for one request. A relay binds it to the thread, tool, source conversation, event and revision."⟩,
      ⟨"receipt", "AC stores the encoded request and its result under the request key."⟩]
    actions := [⟨"retry", "Reuse the key and identical request to recover the stored receipt. A relay gives a new source revision a different key."⟩,
      ⟨"refuse", "Refuse changed input under a used key. Only a question can replay changed bytes when request fields match and command differences are confined to basis and supersedes."⟩]
    principle := "Repeating a request under its key returns the stored receipt instead of applying it again. A workspace receipt alone cannot establish that an external product change happened exactly once."
    evidence := [.lean ``AcWorkspace.replays, .lean ``AcWorkspace.a_changed_decision_never_replays,
      .code "crates/ac-threads/src/threads/commands/replay.rs"] },
  { id := "conversation", name := "Conversation", alias := "thread, comment, inbox", vocabulary := some "thread",
    purpose := "Keep the original messages on a stable target so a summary never replaces or hides what was said."
    needs := []
    state := [⟨"target", "A task, mission, session, document or main role."⟩,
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
    "Accepted work contributes to closure alongside any dropped work.", .lean ``AcJournal.goalClosed⟩,
  ⟨"dropped-work", "task.cancel", "mission.check",
    "A cancellation can close the mission when it finishes the last outstanding task.", .lean ``AcJournal.finished⟩,
  ⟨"goal-placement", "mission.group", "area.lookup",
    "A task inherits its goal’s recorded area. Missing placement stays visible.", .lean ``AcBoard.areaOf⟩,
  ⟨"lasting-area", "mission.check", "area.place",
    "Closing a mission leaves its area available for future goals.", .design "docs/design/Areas.md"⟩,
  ⟨"binding-fences", "relief.bind", "session.act",
    "Only a current binding can exercise the commission within its delegated scope.",
    .lean ``AcWorkspace.commissioned⟩,
  ⟨"main-route-follows", "relief.bind", "conversation.assign",
    "Binding reroutes every conversation that follows main to the new holder and advances its route generation. Existing sorties keep their owners.",
    .code "crates/ac-threads/src/threads/lifecycle.rs"⟩,
  ⟨"reply-survives", "conversation.comment", "relief.inherit",
    "On a main route a valid reply still counts after relief because the author held main when writing it.",
    .lean ``AcWorkspace.responder_exactly⟩,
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
    "The report pins the source commit; the automatic queue, when on, merges a verified integration commit built from that commit and the current base, and checks its head and tested tree.",
    .lean ``AcLanding.currentTest⟩,
  ⟨"install-asks", "landing.install", "conversation.comment",
    "A change that needs a choice is not clear to install until the commander or main has chosen on the conversation.",
    .lean ``AcLanding.installClear⟩,
  ⟨"wake-claims", "wake.run", "task.claim",
    "For new work the woken CLI takes a task through the journal, which allows a claim only from ready and a resume only from a wait whose prerequisites are accepted, so a second take of the same work is refused.",
    .lean ``AcJournal.Action.rule⟩,
  ⟨"merge-never-completes", "landing.merge", "verdict.accept",
    "A merge or green CI is not an input of accept; only the verdict of the holder of the [judging seat](<../crates/ac-cli/src/workspace/Workspace Contract.md#the-judging-seat>) completes the task.",
    .lean ``AcJournal.Action.rule⟩,
  ⟨"wake-returns-route", "wake.release", "conversation.return",
    "Before choosing work and after a turn, the wake tries to return each task conversation the session still holds whose task is " ++
      phasesWhere AcWorker.cronReturn ++ ".", .lean ``AcWorker.cronReturn⟩,
  ⟨"message-wakes", "conversation.comment", "wake.select",
    "An unread message from anyone but the session, written or amended after the take, lets the wake continue the session’s own task in these phases: " ++ phasesWhere (AcWorker.cronResume · · true) ++
      ". A message offered in three resumed turns wakes a waiting task no more. Open prerequisites that a wait names still hold it. Without such a message the phases are: " ++ phasesWhere (AcWorker.cronResume · · false) ++ ".", .lean ``AcWorker.cronResume⟩,
  ⟨"relay-enters-thread", "memory.relay", "conversation.comment",
    "A new dedicated relay posts a reply request. AC includes requested peer replies in main’s obligations.",
    .code "crates/ac-threads/src/threads/owed_messages.rs"⟩,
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
    .code "crates/ac-threads/src/threads/commands/replay.rs"⟩,
  ⟨"correction-changes-result", "memory.correct", "report.report",
    "Even if main was busy, the member should check the corrected request and report the remaining difference.",
    .unverified⟩,
  ⟨"one-effect", "replay.retry", "memory.return",
    "The web board and Grok Bot should point to one request and one authorized effect with the original evidence.",
    .unverified⟩,
  ⟨"ack-before-report", "conversation.acknowledge", "report.report",
    let required := fun engine written => choices ([("main", true), ("commander", false), ("peer", false)].map
      fun (actor, main) => (AcDelivery.needsReadReceipt engine actor main 1 written, actor))
    "The workspace refuses a report until its member acknowledges the selected messages written or amended after its take by " ++ required "other" 2 ++
      ". OpenCode must acknowledge every selected message, including earlier ones by " ++ required "opencode" 0 ++ ".",
    .lean ``AcDelivery.needsReadReceipt⟩]

end AcConcepts
