import Lean

namespace AcDelivery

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

/-- The one rule by which a hook forgets a told fault, whatever its kind:
it was seen to succeed and was last seen ten minutes or more ago. -/
def faultForgotten (succeeded : Bool) (age : Nat) : Bool :=
  succeeded && decide (600 ≤ age)

theorem fault_forgotten_exact (succeeded : Bool) (age : Nat) :
    faultForgotten succeeded age = true ↔ succeeded = true ∧ 600 ≤ age := by
  simp [faultForgotten]

/-- Reconnect an interrupted read within its original two seconds. Times are
absolute milliseconds since the first attempt, never a new request budget.
The main session's hook passes fresh at Stop or when its error marker is empty. -/
def hookRetry (route : String) (fresh : Bool) (elapsed : Nat) : Option Nat :=
  if route == "hook-replies" && fresh then
    if elapsed < 650 then some 650 else
    if elapsed < 1600 then some 1600 else none
  else none

theorem hook_retry_exact (route : String) (fresh : Bool) (elapsed : Nat) :
    (hookRetry route fresh elapsed).isSome = true ↔
    route = "hook-replies" ∧ fresh = true ∧ elapsed < 1600 := by
  unfold hookRetry
  split <;> simp_all <;> split <;> simp_all <;> omega

theorem hook_retry_bound (route : String) (fresh : Bool) (elapsed next : Nat)
    (retry : hookRetry route fresh elapsed = some next) :
    route = "hook-replies" ∧ fresh = true ∧ elapsed < next ∧ next ≤ 1600 ∧
      (next = 650 ∨ next = 1600) := by
  unfold hookRetry at retry
  split at retry
  · rename_i h
    simp at h
    refine ⟨h.1, h.2, ?_⟩
    repeat
      first | split at retry | (simp_all <;> omega)
  · contradiction

/-- A receiver never receives its own message, even when a return would otherwise redeliver it. -/
def notOwn (actor recipient : String) : Bool := !(actor == recipient)

theorem an_own_message_is_never_delivered (actor recipient : String) (h : actor = recipient) :
    notOwn actor recipient = false := by simp [notOwn, h]

/-- Binds and revocations advance a main route by one generation per move.
An assignment followed by return starts a new route at the next generation. -/
def sameRoute (attempt current moves throughGeneration : Nat) : Bool :=
  attempt == current - moves && throughGeneration < attempt

theorem same_route_exactly (attempt current moves throughGeneration : Nat) :
    sameRoute attempt current moves throughGeneration = true ↔
    attempt + moves = current ∧ throughGeneration < attempt := by simp [sameRoute]; omega

/-- The current text must still be held. A hand read needs its original main tenure.
A retained claim suppresses automatic retry even when its outcome is unknown.
Observation changes the label only. Undo removes the attempt and restores the old text. -/
def priorEvidence (held hand retained identity continuous observed hook : Bool) : String :=
  if !held then ""
  else if hand then "acknowledged"
  else if !(retained && identity && continuous) then ""
  else if hook then "hook"
  else if observed then "seen" else "sent"

theorem prior_evidence_exactly (held hand retained identity continuous observed hook : Bool) :
    priorEvidence held hand retained identity continuous observed hook ≠ "" ↔
    held = true ∧ (hand = true ∨ (retained = true ∧ identity = true ∧ continuous = true)) := by
  cases held <;> cases hand <;> cases retained <;> cases identity <;> cases continuous <;>
    cases observed <;> cases hook <;> decide

theorem an_unobserved_claim_remains_sent :
    priorEvidence true false true true true false false = "sent" := by decide

/-- A claim records the request log's position, so once the attempt was seen or handed to a
hook a tenure of its session containing it proves main duty received the text whatever was
assigned later. An unobserved attempt, and one recorded before that, prove it by the route: the same main route, or a conversation still assigned
elsewhere at the attempt's generation, which only main's routes select for another session. -/
def asMain (logged inTenure followsMain unbroken elsewhere : Bool) : Bool :=
  if logged then inTenure else if followsMain then unbroken else elsewhere
theorem as_main_exactly (logged inTenure followsMain unbroken elsewhere : Bool) :
    asMain logged inTenure followsMain unbroken elsewhere = true ↔
      (logged = true ∧ inTenure = true) ∨ (logged = false ∧ followsMain = true ∧ unbroken = true) ∨
      (logged = false ∧ followsMain = false ∧ elsewhere = true) := by
  cases logged <;> cases inTenure <;> cases followsMain <;> cases unbroken <;> cases elsewhere <;> decide

/-- Main duty's history is asked wherever a text is selected for main as main: a conversation
following main, and an answer to main on a conversation assigned elsewhere. A session's own
assigned conversation keeps its per-session reading. -/
def mainRoute (followsMain assigned mainAnswer : Bool) : Bool := followsMain || (!assigned && mainAnswer)
theorem main_route_exactly (followsMain assigned mainAnswer : Bool) :
    mainRoute followsMain assigned mainAnswer = true ↔
      followsMain = true ∨ (assigned = false ∧ mainAnswer = true) := by
  cases followsMain <;> cases assigned <;> cases mainAnswer <;> decide

/-- An unobserved send is a receipt only on a conversation following main, where the page
shows it beside the text; elsewhere the next main is still sent the text. -/
def received (followsMain : Bool) (evidence : String) : Bool :=
  !(evidence == "") && (followsMain || !(evidence == "sent"))
theorem received_exactly (followsMain : Bool) (evidence : String) :
    received followsMain evidence = true ↔
      evidence ≠ "" ∧ (followsMain = true ∨ evidence ≠ "sent") := by
  simp [received]

/-- Main's own posts and exact receipts stay in history across relief, on each main route. -/
def incoming (duty ownPost receipt : Bool) : Bool := !(duty && (ownPost || receipt))
theorem incoming_exactly (duty ownPost receipt : Bool) :
    incoming duty ownPost receipt = true ↔ duty = false ∨ (ownPost = false ∧ receipt = false) := by
  cases duty <;> cases ownPost <;> cases receipt <;> decide

/-- Replies and resolutions belong to the holder at the time of the response. -/
def responder (followsMain bound assigned : Bool) : Bool := if followsMain then bound else assigned
theorem responder_exactly (followsMain bound assigned : Bool) :
    responder followsMain bound assigned = true ↔ (followsMain = true ∧ bound = true) ∨ (followsMain = false ∧ assigned = true) := by
  cases followsMain <;> cases bound <;> cases assigned <;> decide

/-- Worker is a registered non-main non-automated comment; main is write-time. -/
def workerAuthored (session main : Bool) (engine : String) : Bool := session && !main && !automated engine
theorem worker_authored_exactly (session main : Bool) (engine : String) : workerAuthored session main engine = true ↔ session = true ∧ main = false ∧ automated engine = false := by simp [workerAuthored]; cases session <;> cases main <;> cases automated engine <;> simp_all
def noticeKind (kind : String) : Bool := kind == "report_notice" || kind == "wait_notice"
/-- Notices have only the main route. Landing records stay in the workspace. -/
def selectedFor (assigned mainAnswer returnedUnread worker isMain anyAck : Bool) (kind : String) : Bool :=
  if noticeKind kind then isMain && !anyAck
  else !(kind == "landing_review") && (mainAnswer || !worker) &&
    recipientEligible assigned mainAnswer returnedUnread

theorem selected_exactly (assigned mainAnswer returnedUnread worker isMain anyAck : Bool) (kind : String) :
    selectedFor assigned mainAnswer returnedUnread worker isMain anyAck kind = true ↔
      (noticeKind kind = true ∧ isMain = true ∧ anyAck = false) ∨
      (noticeKind kind = false ∧ kind ≠ "landing_review" ∧
       (mainAnswer = true ∨ (worker = false ∧ (assigned = true ∨ returnedUnread = true)))) := by
  by_cases h : noticeKind kind = true
  · simp [selectedFor, h]
  cases assigned <;> cases mainAnswer <;> cases returnedUnread <;> cases worker <;>
    simp [selectedFor, h, recipientEligible]

/-- Whether a message that is itself a task's report or wait still needs main. Every other notice
only refers to a report and keeps its own condition. `current`: the task is reported or waiting on
this one. `dropped`: an edit of the goal's intent reopened the task, so nobody decided on it.
`reviewed`: main recorded a review of it. -/
def awaited (current dropped reviewed : Bool) : Bool := (current || dropped) && !reviewed

theorem awaited_exactly (current dropped reviewed : Bool) :
    awaited current dropped reviewed = true ↔
      (current = true ∨ dropped = true) ∧ reviewed = false := by
  simp [awaited]

/-- Retirement affects automatic delivery alone. Corrections and requests still need attention.
`moot`: the report or wait itself no longer needs main. -/
def retireNotice (amended requested endedDuty verdict finished moot : Bool) : Bool :=
  !amended && !requested && (endedDuty || (verdict && finished) || moot)

theorem retire_notice_exactly (amended requested endedDuty verdict finished moot : Bool) :
    retireNotice amended requested endedDuty verdict finished moot = true ↔
      amended = false ∧ requested = false ∧
        (endedDuty = true ∨ (verdict = true ∧ finished = true) ∨ moot = true) := by
  simp [retireNotice, and_assoc, or_assoc]

/-- Input enters a running turn through its receiver's hook only when the commander wrote it and
the session's adapter reports a character limit; all other input is typed to a ready receiver. -/
def hooked (commander limited : Bool) : Bool := commander && limited

/-- Collect commander input across the pending threads of one session. -/
def pendingCommander (held nextRow : Bool) : Bool := held || nextRow

theorem grouping_pending_threads_preserves_the_hook (rows : List Bool) (limited : Bool) :
    hooked (rows.foldl pendingCommander false) limited =
      rows.any (fun row => hooked row limited) := by
  suffices h : ∀ held, hooked (rows.foldl pendingCommander held) limited =
      (hooked held limited || rows.any (fun row => hooked row limited)) by
    simpa [hooked] using h false
  induction rows with
  | nil => simp
  | cons row rest ih =>
    intro held
    rw [List.foldl_cons, ih, List.any_cons]
    cases held <;> cases row <;> cases limited <;> simp [pendingCommander, hooked]

theorem refresh_preserves_the_hook (rows : List Bool) (limited : Bool) :
    hooked ((rows.filter id).foldl pendingCommander false) limited =
      hooked (rows.foldl pendingCommander false) limited := by
  rw [grouping_pending_threads_preserves_the_hook, grouping_pending_threads_preserves_the_hook]
  induction rows with
  | nil => rfl
  | cons row rest ih => cases row <;> simp [hooked] at ih ⊢ <;> exact ih

end AcDelivery
