---- MODULE PerfValidation ----
EXTENDS Naturals, Sequences, FiniteSets
\* The bounded validation queue is durable across restart. Once overflow
\* occurs the retained prefix may be delivered, but completeness is unknown.
CONSTANT Capacity, Samples
VARIABLES next, accepted, queue, processed, delivered, receipts, reply, overflow
vars == <<next, accepted, queue, processed, delivered, receipts, reply, overflow>>
Init == /\ next = 1 /\ accepted = <<>> /\ queue = <<>> /\ processed = <<>>
        /\ delivered = 0 /\ receipts = [i \in 1..Samples |-> 0]
        /\ reply = FALSE /\ overflow = FALSE
Record == /\ next <= Samples
          /\ IF ~overflow /\ Len(queue) < Capacity
                THEN /\ accepted' = Append(accepted, next)
                     /\ queue' = Append(queue, next) /\ UNCHANGED overflow
                ELSE /\ overflow' = TRUE /\ UNCHANGED <<accepted, queue>>
          /\ next' = next + 1
          /\ UNCHANGED <<processed, delivered, receipts, reply>>
Validate == /\ Len(queue) > 0
            /\ processed' = Append(processed, Head(queue)) /\ queue' = Tail(queue)
            /\ UNCHANGED <<next, accepted, delivered, receipts, reply, overflow>>
Post == /\ delivered < Len(processed) /\ ~reply
        /\ LET i == processed[delivered + 1] IN
             receipts' = [receipts EXCEPT ![i] = IF @ = 0 THEN 1 ELSE @]
        /\ reply' = TRUE
        /\ UNCHANGED <<next, accepted, queue, processed, delivered, overflow>>
Restart == /\ reply /\ reply' = FALSE
           /\ UNCHANGED <<next, accepted, queue, processed, delivered, receipts, overflow>>
Ack == /\ reply /\ delivered' = delivered + 1 /\ reply' = FALSE
       /\ UNCHANGED <<next, accepted, queue, processed, receipts, overflow>>
Next == Record \/ Validate \/ Post \/ Restart \/ Ack
Spec == Init /\ [][Next]_vars /\ WF_vars(Record) /\ WF_vars(Validate)
        /\ WF_vars(Post) /\ SF_vars(Ack)
Bounded == Len(queue) <= Capacity
Ordered == accepted = processed \o queue
ReceiptsOnce == \A i \in 1..Samples : receipts[i] <= 1
OverflowVisible == next - 1 > Len(accepted) => overflow
InputPrefix == \A i \in 1..Len(accepted) : accepted[i] = i
Drained == <> (next = Samples + 1 /\ Len(queue) = 0 /\ delivered = Len(processed))
====
