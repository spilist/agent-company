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
  | .unanswered => "Check the controller host's Overlord service and network"
  | .unmatched => "Register the session's current provider session or reopen it exactly"
  | .ambiguous => "Close every extra pane running this session"
  | .approximate => "Reopen this session exactly with the relieve skill (same thread, no shared writer, configured title), or read and acknowledge pending messages with ac workspace show"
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

end AcDelivery
