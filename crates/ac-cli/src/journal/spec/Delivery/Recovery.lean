import Lean

namespace AcDelivery

/-- What the controller knows of a receiver; only `ready` permits a send. -/
inductive Receiver where
  | unconfigured | unanswered | unmatched | ambiguous | approximate | busy | question | occupied
  | ready
  deriving Repr, DecidableEq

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

/-- What a person must do now for a receiver that cannot take input. A busy or occupied
receiver waits; a question is answered by the person holding it, so it asks for action. -/
def Receiver.action : Receiver → String
  | .unconfigured => "Set AC_OVERLORD for the controller service and restart it"
  | .unanswered => "Check the Overlord service and network of the host named in the reason, or of the controller's own host when none is named"
  | .unmatched => "Register the session's current provider session or reopen it exactly"
  | .ambiguous => "Close every extra pane running this session"
  | .approximate => "Reopen this session exactly with the relieve skill (same thread, no shared writer, configured title), or read pending messages with ac workspace show and acknowledge each with ac workspace apply"
  | .busy => "Wait until the receiver is idle"
  | .question => "Answer or close the receiver's open question"
  | .occupied => "Wait for the in-flight delivery to be seen"
  | .ready => "No action needed"

/-- Whether the receiver state needs a person to act rather than ordinary waiting. -/
def Receiver.needsAction : Receiver → Bool
  | .unconfigured | .unanswered | .unmatched | .ambiguous | .approximate | .question => true
  | .busy | .occupied | .ready => false

theorem needs_action_exactly_for_a_blocked_or_questioned_receiver (r : Receiver) :
    r.needsAction = true ↔ r ≠ .busy ∧ r ≠ .occupied ∧ r ≠ .ready := by
  cases r <;> simp [Receiver.needsAction]

theorem every_receiver_has_an_action (r : Receiver) : r.action ≠ "" := by
  cases r <;> simp [Receiver.action]

/-- Why the receiver refused a message that is still pending at the text it was offered.
`absent`: no current refusal. `inputBox`: overlord could not confirm the receiver's input box
clear (a draft, a menu, a confirmation, a prompt or an unrecognised row), so the advice is to
look rather than to submit. `unreachable`: the send could not reach the overlord whose pane
reading had just answered; a peer's reason names the peer, the controller's own host is unnamed.
`other`: any other refusal, or one recorded before its cause was kept; the shown reason names it.
A refusal that only raced a change (not idle, a question opened, the session guessed) is read
as that receiver state at the next observation, which carries the state's own action. -/
inductive Refusal where
  | absent | inputBox | unreachable | other
  deriving Repr, DecidableEq

/-- How the controller classifies a send that overlord refused: an unreachable overlord is known
by the failed connection itself, and the input box only by overlord's own input-box reason. -/
def Refusal.of (unreachable inputNotClear : Bool) : Refusal :=
  if unreachable then .unreachable else if inputNotClear then .inputBox else .other

def Refusal.action : Refusal → String
  | .absent => Receiver.action .ready
  | .inputBox => "Look at the receiver's pane: overlord could not confirm its input box is clear, so a draft, menu, confirmation or prompt may hold it; resolve that there, or read the held messages with ac workspace show"
  | .unreachable => "Check the Overlord service and network of the host named in the reason, or of the controller's own host when none is named; or read the held messages with ac workspace show"
  | .other => "The receiver refused the held messages for the reason shown; if it persists they cannot be typed there, so read them with ac workspace show"

/-- A ready receiver still blocks delivery while it refused a message that is pending now: the
person acts on the refusal's own cause. A refusal of a message that is no longer pending, or that
was delivered since, is history (`absent`) and asks for nothing. -/
def Receiver.blocked (r : Receiver) (refusal : Refusal) : Bool :=
  r.needsAction || (r == .ready && !(refusal == .absent))

def Receiver.actionFor (r : Receiver) (refusal : Refusal) : String :=
  if r == .ready then refusal.action else r.action

theorem a_ready_receiver_blocks_exactly_while_a_refusal_is_current (refusal : Refusal) :
    Receiver.blocked .ready refusal = !(refusal == .absent) := by
  cases refusal <;> simp [Receiver.blocked, Receiver.needsAction]


theorem refusal_changes_no_other_receiver (r : Receiver) (refusal : Refusal) (h : r ≠ .ready) :
    r.blocked refusal = r.needsAction ∧ r.actionFor refusal = r.action := by
  cases r <;> simp_all [Receiver.blocked, Receiver.actionFor]

theorem input_box_advice_only_when_overlord_reports_the_input_box (r : Receiver) (refusal : Refusal) :
    r.actionFor refusal = Refusal.inputBox.action ↔ r = .ready ∧ refusal = .inputBox := by
  cases r <;> cases refusal <;> simp [Receiver.actionFor, Refusal.action, Receiver.action]

theorem every_refusal_cause_has_its_own_action (a b : Refusal) :
    Receiver.actionFor .ready a = Receiver.actionFor .ready b ↔ a = b := by
  cases a <;> cases b <;> simp [Receiver.actionFor, Refusal.action, Receiver.action]

theorem only_a_failed_connection_reads_as_unreachable (unreachable inputNotClear : Bool) :
    (Refusal.of unreachable inputNotClear = .unreachable ↔ unreachable = true) ∧
    (Refusal.of unreachable inputNotClear = .inputBox ↔ unreachable = false ∧ inputNotClear = true) := by
  cases unreachable <;> cases inputNotClear <;> decide

theorem a_blocked_receiver_has_an_action (r : Receiver) (refusal : Refusal) :
    r.actionFor refusal ≠ "" := by
  cases r <;> cases refusal <;> simp [Receiver.actionFor, Refusal.action, Receiver.action]

end AcDelivery
