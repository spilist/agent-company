---- MODULE Perf ----
EXTENDS Naturals
\* Three ordered effects from the same baseline: work, evidence, recovery.
\* A restart loses the HTTP result. The series and committed receipts survive.
CONSTANT Fault
\* An optional prefix has no valid origin and no committed opening receipt.
\* Retire its entire group atomically, preserving the following incident.
VARIABLES orphan, written, acknowledged, receipts, reply
vars == <<orphan, written, acknowledged, receipts, reply>>
Init == /\ orphan \in BOOLEAN
        /\ written = 0 /\ acknowledged = 0 /\ reply = FALSE
        /\ receipts = [i \in 1..3 |-> 0]
Retire == /\ orphan /\ orphan' = FALSE
          /\ UNCHANGED <<written, acknowledged, receipts, reply>>
Append == /\ written < 3 /\ written' = written + 1
          /\ UNCHANGED <<orphan, acknowledged, receipts, reply>>
Post == /\ ~orphan /\ acknowledged < written /\ ~reply
        /\ LET id == acknowledged + 1 IN
             receipts' = IF receipts[id] = 0 \/ Fault = "newKey"
                         THEN [receipts EXCEPT ![id] = @ + 1] ELSE receipts
        /\ reply' = TRUE /\ UNCHANGED <<orphan, written, acknowledged>>
Restart == /\ reply /\ reply' = FALSE
           /\ UNCHANGED <<orphan, written, acknowledged, receipts>>
Ack == /\ reply /\ acknowledged' = acknowledged + 1
       /\ reply' = FALSE /\ UNCHANGED <<orphan, written, receipts>>
Next == Retire \/ Append \/ Post \/ Restart \/ Ack
\* Eventually collection resumes, the operator is available and a response survives until ack.
Spec == Init /\ [][Next]_vars /\ WF_vars(Retire) /\ WF_vars(Post) /\ SF_vars(Ack)
Unique == \A i \in 1..3 : receipts[i] <= 1
Ordered == /\ acknowledged <= written
           /\ \A i \in 1..3 : /\ (i <= acknowledged => receipts[i] = 1)
                                /\ (receipts[i] > 0 => i <= acknowledged + 1 /\ i <= written)
Delivered == \A i \in 1..3 : (written >= i) ~> (acknowledged >= i)
====
