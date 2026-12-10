---- MODULE FollowupHandoff ----
EXTENDS Naturals

\* An input notice may be handed to a hook and lost; it is not an acknowledgment.
\* A receipt names the exact immutable head and digest. Crash can erase notice display,
\* but never the durable obligation or a recorded acknowledgment.
CONSTANTS AckOnHandoff, CheckIdentity
VARIABLES pending, presented, acknowledged, badAck, badReport
vars == <<pending, presented, acknowledged, badAck, badReport>>
Init == /\ pending = TRUE /\ presented = FALSE /\ acknowledged = FALSE
        /\ badAck = FALSE /\ badReport = FALSE
Handoff == /\ pending /\ presented' = TRUE
           /\ pending' = IF AckOnHandoff THEN FALSE ELSE pending
           /\ UNCHANGED <<acknowledged, badAck, badReport>>
Ack(headMatches, digestMatches) == /\ pending /\ headMatches \in BOOLEAN /\ digestMatches \in BOOLEAN
  /\ (CheckIdentity => (headMatches /\ digestMatches))
  /\ pending' = FALSE /\ acknowledged' = TRUE
  /\ badAck' = (badAck \/ ~headMatches \/ ~digestMatches)
  /\ UNCHANGED <<presented, badReport>>
Crash == /\ presented /\ presented' = FALSE /\ UNCHANGED <<pending, acknowledged, badAck, badReport>>
Report == /\ ~pending /\ badReport' = (badReport \/ ~acknowledged)
          /\ UNCHANGED <<pending, presented, acknowledged, badAck>>
Next == Handoff \/ (\E h,d \in BOOLEAN : Ack(h,d)) \/ Crash \/ Report
Spec == Init /\ [][Next]_vars
ReportRequiresExplicitAcknowledgment == ~badReport
AckRequiresExactIdentity == ~badAck
====
