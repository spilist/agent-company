---- MODULE Delivery ----
EXTENDS Naturals, DeliveryRules

VARIABLES phase, routed, permit, count, receiptRoute, acknowledged, retries
vars == <<phase, routed, permit, count, receiptRoute, acknowledged, retries>>

Init == /\ phase = "pending"
        /\ routed = TRUE
        /\ permit = FALSE
        /\ count = 0
        /\ receiptRoute = FALSE
        /\ acknowledged = FALSE
        /\ retries = 0

Begin == /\ ~permit
         /\ Step(phase, "begin", TRUE, routed, FALSE, FALSE, FALSE) = "uncertain"
         /\ phase' = "uncertain"
         /\ permit' = TRUE
         /\ UNCHANGED <<routed, count, receiptRoute, acknowledged, retries>>

NativeAccept == /\ permit /\ count < 2
                /\ permit' = FALSE
                /\ count' = count + 1
                /\ UNCHANGED <<phase, routed, receiptRoute, acknowledged, retries>>

CrashBeforeSend == /\ permit
                   /\ permit' = FALSE
                   /\ UNCHANGED <<phase, routed, count, receiptRoute, acknowledged, retries>>

SubmissionReceipt == /\ count > 0
                     /\ Step(phase, "submit", TRUE, routed, FALSE, FALSE, FALSE) = "submitted"
                     /\ phase' = "submitted"
                     /\ UNCHANGED <<routed, permit, count, receiptRoute, acknowledged, retries>>

Receive == /\ count > 0
           /\ LET result == Step(phase, "receive", TRUE, routed, FALSE, FALSE, FALSE)
              IN /\ result \in {"received", "stale"}
                 /\ phase' = result
                 /\ acknowledged' = (result = "received")
                 /\ receiptRoute' = routed
           /\ UNCHANGED <<routed, permit, count, retries>>

Reassign == /\ routed /\ routed' = FALSE
            /\ UNCHANGED <<phase, permit, count, receiptRoute, acknowledged, retries>>

Invalidate == /\ Step(phase, "invalidate", TRUE, routed, FALSE, FALSE, FALSE) = "stale"
              /\ phase' = "stale"
              /\ UNCHANGED <<routed, permit, count, receiptRoute, acknowledged, retries>>

\* Here evidence is modeled as true only when no send permission remains and
\* the provider did not accept. The implementation records an operator assertion.
Retry == /\ retries = 0
         /\ Step(phase, "retry", FALSE, routed, TRUE, count = 0, ~permit) = "retryable"
         /\ phase' = "pending"
         /\ retries' = 1
         /\ UNCHANGED <<routed, permit, count, receiptRoute, acknowledged>>

Next == Begin \/ NativeAccept \/ CrashBeforeSend \/ SubmissionReceipt \/ Receive
        \/ Reassign \/ Invalidate \/ Retry
Spec == Init /\ [][Next]_vars
NoDuplicateNativeAcceptance == count <= 1
NoStaleAcknowledgement == acknowledged => receiptRoute
====
