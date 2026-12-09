---- MODULE Delivery ----
EXTENDS Naturals, DeliveryRules

VARIABLES phase, routed, permit, count, receiptRoute, acknowledged
vars == <<phase, routed, permit, count, receiptRoute, acknowledged>>

Init == /\ phase = "pending"
        /\ routed = TRUE
        /\ permit = FALSE
        /\ count = 0
        /\ receiptRoute = FALSE
        /\ acknowledged = FALSE

Begin == /\ ~permit
         /\ Step(phase, "begin", TRUE, routed) = "uncertain"
         /\ phase' = "uncertain"
         /\ permit' = TRUE
         /\ UNCHANGED <<routed, count, receiptRoute, acknowledged>>

NativeAccept == /\ permit /\ count < 2
                /\ permit' = FALSE
                /\ count' = count + 1
                /\ UNCHANGED <<phase, routed, receiptRoute, acknowledged>>

CrashBeforeSend == /\ permit
                   /\ permit' = FALSE
                   /\ UNCHANGED <<phase, routed, count, receiptRoute, acknowledged>>

SubmissionReceipt == /\ count > 0
                     /\ Step(phase, "submit", TRUE, routed) = "submitted"
                     /\ phase' = "submitted"
                     /\ UNCHANGED <<routed, permit, count, receiptRoute, acknowledged>>

Receive == /\ count > 0
           /\ LET result == Step(phase, "receive", TRUE, routed)
              IN /\ result \in {"received", "stale"}
                 /\ phase' = result
                 /\ acknowledged' = (result = "received")
                 /\ receiptRoute' = routed
           /\ UNCHANGED <<routed, permit, count>>

Reassign == /\ routed /\ routed' = FALSE
            /\ UNCHANGED <<phase, permit, count, receiptRoute, acknowledged>>

Invalidate == /\ Step(phase, "invalidate", TRUE, routed) = "stale"
              /\ phase' = "stale"
              /\ UNCHANGED <<routed, permit, count, receiptRoute, acknowledged>>

Next == Begin \/ NativeAccept \/ CrashBeforeSend \/ SubmissionReceipt \/ Receive
        \/ Reassign \/ Invalidate
Spec == Init /\ [][Next]_vars
NoDuplicateNativeAcceptance == count <= 1
NoStaleAcknowledgement == acknowledged => receiptRoute
====
