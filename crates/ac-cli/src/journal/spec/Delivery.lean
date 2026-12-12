import Lean
import Translate

namespace AcDelivery

/-- A debt gate may block only while the advertised escape command is available. -/
def debtGate (owed escape : Bool) : Bool := owed && escape

theorem a_block_has_an_executable_escape (owed escape : Bool)
    (blocked : debtGate owed escape = true) : escape = true := by
  simp [debtGate] at blocked
  exact blocked.2

/-- A conversation is due when a non-automated author wrote unread input (`direct`) or its
oldest unread input has waited at least the conversation's hold. -/
def due (hold age : Nat) (direct : Bool) : Bool := direct || hold ≤ age

theorem input_is_due_exactly_when_direct_or_held_long_enough (hold age : Nat) (direct : Bool) :
    due hold age direct = true ↔ direct = true ∨ hold ≤ age := by simp [due]

theorem waiting_never_postpones_due_input (hold age later : Nat) (direct : Bool)
    (isDue : due hold age direct = true) (after : age ≤ later) : due hold later direct = true := by
  simp [due] at *; rcases isDue with h | h
  · exact Or.inl h
  · exact Or.inr (by omega)

/-- An author is automated when its session's engine is one of ac's own reporter kinds; every
other engine is an agent, so a new agent needs no change here. -/
def automated (engine : String) : Bool := engine == "watch" || engine == "systemd"

theorem only_the_reporter_kinds_are_automated (engine : String) :
    automated engine = true ↔ engine = "watch" ∨ engine = "systemd" := by simp [automated]

/-- A receiver gets its assigned conversation, and main also gets answers to questions it asked
in any conversation. Acknowledgements still belong to the receiver. -/
def recipientEligible (assigned mainAnswer returnedUnread : Bool) : Bool := assigned || mainAnswer || returnedUnread

theorem selected_exactly_for_assignment_main_answer_or_return (assigned mainAnswer returnedUnread : Bool) :
    recipientEligible assigned mainAnswer returnedUnread = true ↔ assigned = true ∨ mainAnswer = true ∨ returnedUnread = true := by simp [recipientEligible, or_assoc]

/-- A receiver never receives its own message, even when a return would otherwise redeliver it. -/
def notOwn (actor recipient : String) : Bool := !(actor == recipient)

theorem an_own_message_is_never_delivered (actor recipient : String) (h : actor = recipient) :
    notOwn actor recipient = false := by simp [notOwn, h]

/-- Worker is a registered non-main non-automated comment; main is write-time. -/
def workerAuthored (session main : Bool) (engine : String) : Bool := session && !main && !automated engine
theorem worker_authored_exactly (session main : Bool) (engine : String) : workerAuthored session main engine = true ↔ session = true ∧ main = false ∧ automated engine = false := by simp [workerAuthored]; cases session <;> cases main <;> cases automated engine <;> simp_all
def noticeKind (kind : String) : Bool := kind == "report_notice" || kind == "wait_notice"
def noticePending (kind : String) (isMain anyAck : Bool) : Bool := noticeKind kind && isMain && !anyAck
theorem notice_pending_exactly (kind : String) (isMain anyAck : Bool) : noticePending kind isMain anyAck = true ↔ noticeKind kind = true ∧ isMain = true ∧ anyAck = false := by simp [noticePending]; cases noticeKind kind <;> cases isMain <;> cases anyAck <;> simp
/-- Selected when notice, mainAnswer, or non-worker eligible. -/
def selectedFor (assigned mainAnswer returnedUnread worker notice : Bool) : Bool := (notice || mainAnswer || !worker) && (recipientEligible assigned mainAnswer returnedUnread || notice)
theorem selected_exactly (assigned mainAnswer returnedUnread worker notice : Bool) : selectedFor assigned mainAnswer returnedUnread worker notice = true ↔ notice = true ∨ mainAnswer = true ∨ (worker = false ∧ (assigned = true ∨ returnedUnread = true)) := by cases assigned <;> cases mainAnswer <;> cases returnedUnread <;> cases worker <;> cases notice <;> simp [selectedFor, recipientEligible]

/-- Whether a pane overlord lists runs a registered session: its session is the registered
provider session. -/
def runs (provider session : String) : Bool := session == provider

/-- Whether overlord's word for a pane's state says its agent waits for a new message. -/
def isIdle (state : String) : Bool := state == "idle"

/-- What overlord reports of a pane that runs the session. -/
structure Pane where
  idle : Bool
  approximate : Bool
  asked : Bool

/-- What the controller knows of a receiver; only `ready` permits a send. -/
inductive Receiver where
  | unconfigured | unanswered | unmatched | ambiguous | approximate | busy | question | occupied
  | ready
  deriving Repr, DecidableEq

def receiver (configured answered flying : Bool) (panes : List Pane) : Receiver :=
  if !configured then .unconfigured
  else if !answered then .unanswered
  else match panes with
    | [] => .unmatched
    | pane :: rest =>
      if !rest.isEmpty then .ambiguous
      else if pane.approximate then .approximate
      else if !pane.idle then .busy
      else if pane.asked then .question
      else if flying then .occupied
      else .ready

theorem a_receiver_is_ready_exactly_as_one_certain_idle_free_pane_without_a_question
    (configured answered flying : Bool) (panes : List Pane) :
    receiver configured answered flying panes = .ready ↔
      configured = true ∧ answered = true ∧ flying = false ∧ ∃ pane, panes = [pane] ∧
        pane.idle = true ∧ pane.approximate = false ∧ pane.asked = false := by
  cases configured <;> cases answered <;> simp [receiver]
  cases panes with
  | nil => simp
  | cons pane rest =>
    obtain ⟨idle, approximate, asked⟩ := pane
    cases rest <;> cases idle <;> cases approximate <;> cases asked <;> cases flying <;> simp

/-- Whether some host did not answer, from the answered flags of every host read. -/
def down (answered : List Bool) : Bool := answered.any (fun a => !a)

theorem a_host_is_down_exactly_when_some_flag_is_false (answered : List Bool) :
    down answered = true ↔ ∃ a ∈ answered, a = false := by
  simp [down]

/-- The receiver across hosts, from the facts read: whether some host is down, whether more
than one host holds the session, and the panes on the one holding host when there is one. The
controller gathers those facts; only answering hosts list panes, and with more than one holder
the panes are ignored. Ready only through a single holder's one certain idle free pane, with no
holder it reads uncertain while some host is down and unmatched once every host answered
without the session, and more than one holder reads ambiguous and nothing is sent. -/
def addressed (configured downed moreThanOne : Bool) (panes : List Pane) (flying : Bool) : Receiver :=
  if !configured then .unconfigured
  else if moreThanOne then .ambiguous
  else match panes with
    | [] => if downed then .unanswered else .unmatched
    | pane :: rest => if !rest.isEmpty then .ambiguous else receiver true true flying [pane]

theorem addressed_is_ready_only_with_one_holder
    (configured downed moreThanOne : Bool) (panes : List Pane) (flying : Bool)
    (ready : addressed configured downed moreThanOne panes flying = .ready) :
    configured = true ∧ flying = false ∧ moreThanOne = false ∧
      ∃ pane, panes = [pane] ∧ pane.idle = true ∧ pane.approximate = false ∧ pane.asked = false := by
  cases configured with
  | false => simp [addressed] at ready
  | true =>
    cases moreThanOne with
    | true => simp [addressed] at ready
    | false =>
      cases panes with
      | nil => simp [addressed] at ready; split at ready <;> simp at ready
      | cons pane rest =>
        cases rest with
        | nil =>
          simp [addressed] at ready
          obtain ⟨_, _, flyingF, q, hp, idle, approx, asked⟩ :=
            (a_receiver_is_ready_exactly_as_one_certain_idle_free_pane_without_a_question true true flying [pane]).mp ready
          cases hp
          exact ⟨rfl, flyingF, rfl, pane, rfl, idle, approx, asked⟩
        | cons _ _ => simp [addressed] at ready

theorem addressed_with_no_holder_and_a_down_host_is_unanswered
    (downed moreThanOne : Bool) (flying : Bool)
    (hdown : downed = true) (hmulti : moreThanOne = false) :
    addressed true downed moreThanOne [] flying = .unanswered := by
  simp [addressed, hdown, hmulti]

theorem addressed_with_two_holders_is_ambiguous
    (configured downed : Bool) (panes : List Pane) (flying : Bool) :
    addressed configured downed true panes flying = .ambiguous ∨ configured = false := by
  by_cases hc : configured = false
  · exact Or.inr hc
  · left
    have hcTrue : configured = true := by cases configured <;> simp_all
    simp [addressed, hcTrue]

/-- Panes are observed for a page while its last request is this many seconds old; after that the
last observation is forgotten. -/
def watched (age : Nat) : Bool := decide (age < 10)

theorem panes_are_watched_and_shown_for_ten_seconds (age : Nat) :
    watched age = true ↔ age < 10 := by simp [watched]

/-- Whether overlord certainly names the one pane that runs the session; a conversation links to
its receiver's pane only then. -/
def Receiver.certain (known : Receiver) : Bool :=
  known == .busy || known == .question || known == .occupied || known == .ready

theorem a_pane_is_certain_exactly_when_overlord_answered_with_one_pane_it_is_sure_of
    (configured answered flying : Bool) (panes : List Pane) :
    (receiver configured answered flying panes).certain = true ↔
      configured = true ∧ answered = true ∧ ∃ pane, panes = [pane] ∧ pane.approximate = false := by
  cases configured <;> cases answered <;> simp [receiver, Receiver.certain]
  cases panes with
  | nil => simp
  | cons pane rest =>
    obtain ⟨idle, approximate, asked⟩ := pane
    cases rest <;> cases idle <;> cases approximate <;> cases asked <;> cases flying <;> simp

/-- An unseen attempt of this age in seconds still keeps its session to itself. -/
def inFlight (age : Nat) : Bool := decide (age < 30)

/-- Whether a session has an attempt in flight, from the ages of its unseen attempts. -/
def occupied (unseen : List Nat) : Bool := !unseen.all fun age => !inFlight age

theorem a_session_is_occupied_exactly_while_an_unseen_attempt_is_in_flight (unseen : List Nat) :
    occupied unseen = true ↔ ∃ age ∈ unseen, age < 30 := by simp [occupied, inFlight]

/-- The seconds overlord has to answer a request to type. -/
def answerLimit : Nat := 10

/-- A refusal is read within the answer limit, so the attempt it takes back is still in flight and
no other attempt of its session was recorded since. -/
theorem a_refusal_is_read_while_its_attempt_is_in_flight (age : Nat) (answered : age ≤ answerLimit) :
    inFlight age = true := by simp [inFlight, answerLimit] at *; omega

def sendable (known : Receiver) (owed : Bool) : Bool := known == .ready && owed

/-- Unread commander input takes precedence over a reminder sharing its delivery fence. -/
def nudgeDue (owed unread changed : Bool) (age : Nat) : Bool := owed && !unread && (changed || 180 ≤ age)

theorem nudge_requires_owed_and_read (owed unread changed : Bool) (age : Nat)
    (due : nudgeDue owed unread changed age) : owed ∧ ¬ unread := by simp [nudgeDue] at *; exact due.1

theorem input_is_sent_exactly_to_a_ready_receiver_of_a_due_conversation
    (known : Receiver) (owed : Bool) :
    sendable known owed = true ↔ known = .ready ∧ owed = true := by simp [sendable]

/-- An attempt counts as seen when a pane that certainly runs its session shows a request naming
it. -/
def seen (matched approximate named : Bool) : Bool := matched && !approximate && named

/-- What a receiver holds of a message is the number of the last amendment it was given with it,
zero for the original text, or nothing. It is owed the message while it holds nothing, and owed a
correction while it holds a text older than the latest. -/
def outstanding (held : Option Nat) (latest : Nat) : Bool := !held.any (latest ≤ ·)

/-- An outstanding text is a correction when the receiver already holds an earlier text of the message;
a message amended before it was received leaves once, with its latest text. -/
def correction (held : Option Nat) (latest : Nat) : Bool := held.any (· < latest)

theorem a_text_is_owed_exactly_to_a_receiver_holding_nothing_or_an_older_text
    (held : Option Nat) (latest : Nat) :
    outstanding held latest = true ↔ held = none ∨ ∃ had, held = some had ∧ had < latest := by
  cases held <;> simp [outstanding]

theorem a_correction_goes_exactly_to_a_receiver_that_holds_an_older_text
    (held : Option Nat) (latest : Nat) :
    correction held latest = true ↔ ∃ had, held = some had ∧ had < latest := by
  cases held <;> simp [correction]

theorem every_correction_is_outstanding (held : Option Nat) (latest : Nat)
    (corrects : correction held latest = true) : outstanding held latest = true := by
  cases held <;> simp_all [correction, outstanding]

/-- Giving a receiver the latest text ends what it is owed, so one amendment is delivered once. -/
theorem nothing_is_owed_once_the_latest_text_is_held (latest : Nat) :
    outstanding (some latest) latest = false := by simp [outstanding]

theorem an_unamended_message_is_never_corrected (held : Option Nat) :
    correction held 0 = false := by cases held <;> simp [correction]

/-- What a receiver holds after it acknowledges by hand that it read the text numbered `read`:
that text, unless it already holds a later one. An acknowledgement names the text that was read,
so a receiver that read only an earlier text is still owed the correction. -/
def acknowledged (held : Option Nat) (read : Nat) : Nat :=
  match held with
  | some had => if had < read then read else had
  | none => read

theorem an_acknowledgement_holds_exactly_the_later_of_the_text_read_and_the_text_held
    (held : Option Nat) (read : Nat) :
    acknowledged held read = match held with | some had => max had read | none => read := by
  cases held with
  | none => simp [acknowledged]
  | some had => simp only [acknowledged]; split <;> omega

/-- Acknowledging an earlier text than the latest leaves the correction owed. -/
theorem a_correction_stays_owed_after_acknowledging_an_earlier_text
    (held : Option Nat) (read latest : Nat) (earlier : read < latest)
    (owed : outstanding held latest = true) :
    outstanding (some (acknowledged held read)) latest = true := by
  cases held with
  | none => simp [acknowledged, outstanding]; omega
  | some had =>
    have older : had < latest := by simpa [outstanding] using owed
    simp only [acknowledged]; split <;> simp [outstanding] <;> omega

theorem nothing_is_owed_after_acknowledging_the_latest_text (held : Option Nat) (latest : Nat)
    (within : ∀ had, held = some had → had ≤ latest) :
    outstanding (some (acknowledged held latest)) latest = false := by
  cases held with
  | none => simp [acknowledged, outstanding]
  | some had =>
    have := within had rfl
    simp only [acknowledged]; split <;> simp [outstanding] <;> omega

/-- What a receiver holds once an attempt that gave it the text numbered `gave` was refused: what
it held before that attempt (`corrects`, nothing for a first text), but only while it still holds
the refused text. A text it was given or acknowledged since stays held. -/
def restored (held : Option Nat) (gave : Nat) (corrects : Option Nat) : Option Nat :=
  match held with
  | some had => if had == gave then corrects else some had
  | none => none

theorem a_refusal_takes_back_exactly_the_text_its_attempt_gave
    (held : Option Nat) (gave : Nat) (corrects : Option Nat) :
    restored held gave corrects = if held = some gave then corrects else held := by
  cases held <;> simp [restored]

/-- The bytes of one typed text. -/
def limit : Nat := 12288
/-- The most messages one typed text holds. -/
def most : Nat := 50

/-- The bytes left for messages under a heading of that size. -/
def budget (heading : Nat) : Nat := limit - heading

/-- A message this large cannot be typed even alone and is replaced by a line naming it. -/
def oversize (heading size : Nat) : Bool := decide (budget heading < size)

/-- How many of the oldest unread messages leave together, from their sizes as typed. -/
def batch (left room : Nat) : List Nat → Nat
  | [] => 0
  | size :: rest =>
    if decide (0 < room) && decide (size ≤ left) then batch (left - size) (room - 1) rest + 1 else 0

def selected (heading : Nat) (sizes : List Nat) : Nat := batch (budget heading) most sizes

theorem a_message_joins_exactly_while_room_and_bytes_last (sizes : List Nat) :
    ∀ left room index, index < batch left room sizes ↔
      index < room ∧ index < sizes.length ∧ (sizes.take (index + 1)).sum ≤ left := by
  induction sizes with
  | nil => simp [batch]
  | cons size rest ih =>
    intro left room index
    by_cases fits : 0 < room ∧ size ≤ left
    · cases index with
      | zero => simp [batch, fits]
      | succ index => simp [batch, fits, ih]; omega
    · have none : batch left room (size :: rest) = 0 := by simp [batch]; omega
      simp [none]; omega

theorem a_message_is_selected_exactly_within_fifty_and_the_byte_limit
    (heading index : Nat) (sizes : List Nat) :
    index < selected heading sizes ↔
      index < 50 ∧ index < sizes.length ∧ (sizes.take (index + 1)).sum ≤ 12288 - heading :=
  a_message_joins_exactly_while_room_and_bytes_last sizes _ _ index

/-- Input enters a running turn through its receiver's hook only when the commander wrote it and
the session's adapter reports a character limit; all other input is typed to a ready receiver. -/
def hooked (commander limited : Bool) : Bool := commander && limited

/-- A hook moment carries input only when no subagent raised it. -/
def momentary (subagent : Bool) : Bool := !subagent

/-- A claim, typed or by hook, is granted to the registered session with unread input and no
attempt in flight. -/
def granted (provider session : String) (unread flying : Bool) : Bool :=
  runs provider session && unread && !flying

theorem a_claim_is_granted_exactly_to_the_registered_session_with_unread_input_and_none_in_flight
    (provider session : String) (unread flying : Bool) : granted provider session unread flying = true ↔
      session = provider ∧ unread = true ∧ flying = false := by simp [granted, runs, and_assoc]

/-- The bytes withheld from a text for a hook, whose adapter counts characters. -/
def reserve (characters : Nat) : Nat := limit - characters

theorem a_hook_text_stays_under_the_adapters_characters (characters heading : Nat)
    (fits : heading ≤ characters) : heading + budget (heading + reserve characters) ≤ characters := by
  simp [budget, reserve, limit]; omega

/-- What the page adds beside waiting input that a hook would carry (`owed`): the channel is off
without a marker, and unproven until the session's hook has claimed once. -/
def channelNote (owed marked proven : Bool) : String :=
  if !owed || (marked && proven) then ""
  else "Mid-turn channel is off: " ++
    (if marked then "this session's hook has not claimed yet" else "the controller has no writable runtime directory")

theorem the_page_says_the_channel_is_off_exactly_for_hook_input_without_a_marker_or_a_first_claim
    (owed marked proven : Bool) : channelNote owed marked proven ≠ "" ↔
      owed = true ∧ (marked = false ∨ proven = false) := by
  cases owed <;> cases marked <;> cases proven <;> decide

def Receiver.label : Receiver → String
  | .unconfigured => "Not delivered: AC_OVERLORD is not set"
  | .unanswered => "Waiting: overlord did not answer"
  | .unmatched => "Waiting: the session id changed or its pane closed; register the session again"
  | .ambiguous => "Waiting: more than one pane runs the registered session"
  | .approximate => "Waiting: overlord is not certain which session the pane runs"
  | .busy => "Waiting: the receiver is not idle"
  | .question => "Waiting: the receiver has a question open"
  | .occupied => "Waiting: another delivery to this session is in flight"
  | .ready => "Waiting to deliver"

/-- How one message's delivery reads on the page. -/
inductive Status where
  | written | unassigned | waiting | sent | seen
  deriving Repr, DecidableEq

/-- A message is `written` while it is its author's draft; once the author sends it, it is posted
with the workspace, and `acknowledged`, `sent` and `seen` speak of the delivery of its latest text
to its receiver. The page says send only of the author's act and deliver only of the workspace's. -/
def status (posted assigned acknowledged sent seen : Bool) : Status :=
  if !posted then .written
  else if !assigned then .unassigned
  else if sent && !seen then .sent
  else if seen || acknowledged then .seen
  else .waiting

theorem a_message_reads_as_sent_exactly_when_typed_for_its_receiver_and_not_seen
    (posted assigned acknowledged sent seen : Bool) :
    status posted assigned acknowledged sent seen = .sent ↔
      posted = true ∧ assigned = true ∧ sent = true ∧ seen = false := by
  cases posted <;> cases assigned <;> cases acknowledged <;> cases sent <;> cases seen <;> decide

theorem a_message_reads_as_written_exactly_until_it_is_posted
    (posted assigned acknowledged sent seen : Bool) :
    status posted assigned acknowledged sent seen = .written ↔ posted = false := by
  cases posted <;> cases assigned <;> cases acknowledged <;> cases sent <;> cases seen <;> decide

def Status.name : Status → String
  | .written => "written" | .unassigned => "unassigned" | .waiting => "waiting" | .sent => "sent" | .seen => "seen"

/-- How a commander instruction stands for a returning main: valid, superseded by an
explicit link, or uncertain when ordering or coverage is unknown or a later commander
message exists without such a link. Nothing is guessed from text similarity. -/
inductive Standing where
  | valid | superseded | uncertain
  deriving Repr, DecidableEq

/-- `superseded` is an explicit invalidation (a declined or resolved outcome).
`later` is another commander message in the same conversation. Without the link the
earlier instruction is uncertain, not valid. An answered outcome responds without
invalidating. -/
def standing (ordered covered superseded later : Bool) : Standing :=
  if !ordered || !covered then .uncertain
  else if superseded then .superseded
  else if later then .uncertain
  else .valid

/-- Only a valid instruction is delivered as current. -/
def delivered (s : Standing) : Bool := s == .valid

theorem a_superseded_instruction_is_never_delivered : delivered .superseded = false := by decide
theorem an_uncertain_instruction_is_never_guessed_as_valid : delivered .uncertain = false := by decide
theorem standing_is_valid_exactly_when_ordered_covered_neither_superseded_nor_later
    (ordered covered superseded later : Bool) :
    standing ordered covered superseded later = .valid ↔
      ordered = true ∧ covered = true ∧ superseded = false ∧ later = false := by
  cases ordered <;> cases covered <;> cases superseded <;> cases later <;> decide

def readable : String :=
  "Input is typed into a receiver's pane through overlord. A receiver is ready when overlord answered, exactly one pane runs the registered provider session, and that pane is certainly identified, idle and without an open question. A session on another machine is addressed the same way through overlord's peers: input is sent only to the one answering host that holds the session, it waits while its host does not answer, and two hosts holding it reads as ambiguous with nothing sent. A conversation with a hold is due once its oldest unread input has waited that long or a non-automated author has written unread input; without a hold it is always due. An author is automated when its session's engine is one of ac's reporter kinds, watch and systemd. An unread commander message takes precedence over an idle reminder to main. One typed text holds the oldest unread messages of one due conversation, at most fifty and at most 12288 bytes; a message too large to type alone is replaced by a line naming it. The attempt and the acknowledgement of its messages are recorded before the request, and an attempt is never typed again. A session receives no second text while an attempt is unseen and younger than thirty seconds. An attempt is seen when a certainly identified pane of its session shows a request naming it. A receiver holds the latest text it was given of each message: an amended message it has not received leaves once with its latest text, and one it already holds is owed once more, as a correction that names what it replaces. An acknowledgement made by hand names the text that was read and never lowers what the receiver holds, and a refused attempt takes back only the text it gave. Input the commander wrote for a session whose adapter reports a character limit is also handed, as context and never typed, to that session's own hook at a stop or a tool boundary that no subagent raised; the claim is granted to the registered provider session with unread input and no attempt in flight, and its text stays under the adapter's limit and starts with a line stating who posted it, where and when. A worker session's comment is a conversation record: it is never typed to any session and stays readable in the conversation, except a report or wait notice identified by its structured source kind which is typed once to the current main; a worker asks through its report or wait notice, an open promise (show only), or an answer; only the commander's, the current main's, automated, non-session system comments, and report or wait notices to main are typed, with an answer to the current main's question preempting suppression. Typing, work completion and knowledge incorporation are distinct.\n"

rust_module rules where
  emit_fn due
  emit_fn automated
  emit_fn recipientEligible
  emit_fn notOwn
  emit_fn workerAuthored
  emit_fn noticeKind
  emit_fn noticePending
  emit_fn selectedFor
  emit_fn runs
  emit_fn isIdle
  emit_type Pane
  emit_type Receiver "#[derive(serde::Serialize, serde::Deserialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_fn receiver
  emit_fn down
  emit_fn addressed
  emit_fn Receiver.label
  emit_fn Receiver.certain
  emit_fn watched
  emit_fn inFlight
  emit_fn occupied
  emit_fn answerLimit
  emit_fn sendable
  emit_fn nudgeDue
  emit_fn seen
  emit_fn outstanding
  emit_fn correction
  emit_fn acknowledged
  emit_fn restored
  emit_fn limit
  emit_fn most
  emit_fn budget
  emit_fn oversize
  emit_fn batch
  emit_fn hooked
  emit_fn momentary
  emit_fn debtGate
  emit_fn granted
  emit_fn reserve
  emit_fn channelNote
  emit_type Standing "#[derive(serde::Serialize, serde::Deserialize)]\n#[serde(rename_all = \"snake_case\")]"
  emit_fn standing
  emit_fn delivered

def rustSource : String :=
  "// Generated from journal/spec/Delivery.lean.\n" ++
  "pub const RULES: &str = " ++ (Lean.Json.str readable).compress ++ ";\n\n" ++ rules.rust

def bools : List Bool := [false, true]

def tsSource : String :=
  "// Generated from journal/spec/Delivery.lean.\n" ++
  "export const inputStates = [" ++ String.intercalate ", " (bools.flatMap fun p => bools.flatMap fun a =>
    bools.flatMap fun k => bools.flatMap fun s => bools.map fun n =>
      "'" ++ (status p a k s n).name ++ "'") ++ "] as const;\n" ++
  "export type InputState = typeof inputStates[number];\n" ++
  "export const handed = 'Handed to the agent\\'s hook at';\n" ++
  "export const inputLabels: Record<InputState, string> = { written: 'Written; not sent', unassigned: 'Posted; no receiver assigned', waiting: 'Waiting to deliver', sent: 'Delivered; not yet seen', seen: 'Seen by' };\n" ++
  "export function inputState(posted: boolean, assigned: boolean, acknowledged: boolean, sent: boolean, seen: boolean): InputState {\n" ++
  "  const index = Number(posted) * 16 + Number(assigned) * 8 + Number(acknowledged) * 4 + Number(sent) * 2 + Number(seen);\n" ++
  "  return inputStates[index]!;\n}\n"

end AcDelivery
