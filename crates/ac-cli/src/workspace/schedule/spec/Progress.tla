---- MODULE Progress ----
EXTENDS Naturals
\* Abstract assignment identities; observations and durable notices survive restart.
CONSTANT Fault
VARIABLES active, observed, posted, paused, claimed, restarts
vars == <<active, observed, posted, paused, claimed, restarts>>
Init == /\ active = 1 /\ observed = 0 /\ posted = [i \in 1..2 |-> 0]
        /\ paused = FALSE /\ claimed = {} /\ restarts = 0
Observe == /\ active \in 1..2
           /\ IF observed = active /\ ~paused
                 THEN posted' = [posted EXCEPT ![active] = IF @ = 0 \/ Fault = "repeat_notice" THEN @ + 1 ELSE @]
                 ELSE UNCHANGED posted
           /\ observed' = active
           /\ UNCHANGED <<active, paused, claimed, restarts>>
Wait == /\ ~paused /\ paused' = TRUE /\ UNCHANGED <<active, observed, posted, claimed, restarts>>
Resume == /\ paused /\ paused' = FALSE /\ UNCHANGED <<active, observed, posted, claimed, restarts>>
Replace == /\ active < 2 /\ active' = active + 1 /\ UNCHANGED <<observed, posted, paused, claimed, restarts>>
Report == /\ active \in 1..2 /\ active' = 3 /\ UNCHANGED <<observed, posted, paused, claimed, restarts>>
Claim(i) == /\ i \in 1..2 /\ posted[i] = 1 /\ active = i /\ ~paused
            /\ claimed' = claimed \cup {i} /\ UNCHANGED <<active, observed, posted, paused, restarts>>
Restart == /\ restarts < 1 /\ restarts' = restarts + 1 /\ UNCHANGED <<active, observed, posted, paused, claimed>>
Next == Observe \/ Wait \/ Resume \/ Replace \/ Report \/ (\E i \in 1..2 : Claim(i)) \/ Restart
Spec == Init /\ [][Next]_vars
OneNotice == \A i \in 1..2 : posted[i] <= 1
\* The claim action itself rechecks current identity and pause; history may later change.
ClaimIsCurrent == [][\A i \in 1..2 : (i \notin claimed /\ i \in claimed') => (active = i /\ ~paused)]_vars
====
