---- MODULE Duty ----
EXTENDS Naturals, DutyRules

\* One standing condition, its reporter and the controller; Change and Tell come from the Lean
\* definition. The reporter sends what its check read, the controller applies reports in any
\* order or never, and a sight of lasting unknown also stands for the controller's own clock
\* finding the reporter silent. The reporter reads which occurrence is open and untold, and asks
\* the controller to post under a request key made from that occurrence alone; a request can be
\* delivered again at any time. A restarted reporter forgets what it read and sent, and a restarted
\* controller keeps only what it stored. Fault names a deliberately broken variant; "none" is the
\* implementation.
CONSTANTS Reports, Tries, Restarts, Fault
Sights == {"ok", "attention", "unknown", "absent"}

VARIABLES taken, flying, active, number, fines, keys, posts, believed, tries, mail, restarts
vars == <<taken, flying, active, number, fines, keys, posts, believed, tries, mail, restarts>>

Init == /\ taken = 0
        /\ flying = {}
        /\ active = FALSE
        /\ number = 0
        /\ fines = 0
        /\ keys = {}
        /\ posts = [n \in 1..Reports |-> 0]
        /\ believed = {}
        /\ tries = 0
        /\ mail = {}
        /\ restarts = 0

Report == /\ taken < Reports
          /\ taken' = taken + 1
          /\ \E seen \in Sights, lasted \in BOOLEAN :
               flying' = flying \cup {<<taken + 1, seen, lasted>>}
          /\ UNCHANGED <<active, number, fines, keys, posts, believed, tries, mail, restarts>>

Lose == /\ \E report \in flying : flying' = flying \ {report}
        /\ UNCHANGED <<taken, active, number, fines, keys, posts, believed, tries, mail, restarts>>

Rule(seen, lasted) == IF Fault = "unknown_ends" /\ active /\ seen = "unknown"
                      THEN "finish" ELSE Change(active, seen, lasted)

Sight == \E report \in flying :
           /\ flying' = flying \ {report}
           /\ active' = CASE Rule(report[2], report[3]) = "begin" -> TRUE
                          [] Rule(report[2], report[3]) = "finish" -> FALSE
                          [] OTHER -> active
           /\ number' = IF Rule(report[2], report[3]) = "begin" THEN number + 1 ELSE number
           /\ fines' = IF report[2] \in {"ok", "absent"} /\ Rule(report[2], report[3]) = "finish"
                       THEN fines + 1 ELSE fines
           /\ UNCHANGED <<taken, keys, posts, believed, tries, mail, restarts>>

\* The reporter reads the open occurrence from a receipt and decides whom to tell.
Read == /\ \E owned \in BOOLEAN : Tell(active, number \in {key[1] : key \in keys}, owned) # "nothing"
        /\ believed' = believed \cup {number}
        /\ UNCHANGED <<taken, flying, active, number, fines, keys, posts, tries, mail, restarts>>

Key(n) == IF Fault = "fresh_key" THEN <<n, tries + 1>> ELSE <<n, 0>>

Send == /\ tries < Tries
        /\ \E n \in believed : mail' = mail \cup {Key(n)}
        /\ tries' = tries + 1
        /\ UNCHANGED <<taken, flying, active, number, fines, keys, posts, believed, restarts>>

\* The controller stores the key and the comment in one transaction; the request stays deliverable.
Post == /\ \E key \in mail \ keys :
             /\ keys' = keys \cup {key}
             /\ posts' = [posts EXCEPT ![key[1]] = @ + 1]
        /\ UNCHANGED <<taken, flying, active, number, fines, believed, tries, mail, restarts>>

RestartReporter == /\ restarts < Restarts
                   /\ restarts' = restarts + 1
                   /\ believed' = {}
                   /\ UNCHANGED <<taken, flying, active, number, fines, keys, posts, tries, mail>>

RestartController == /\ restarts < Restarts
                     /\ restarts' = restarts + 1
                     /\ keys' = IF Fault = "volatile_keys" THEN {} ELSE keys
                     /\ UNCHANGED <<taken, flying, active, number, fines, posts, believed, tries, mail>>

Next == Report \/ Lose \/ Sight \/ Read \/ Send \/ Post \/ RestartReporter \/ RestartController
Spec == Init /\ [][Next]_vars

OnePostPerOccurrence == \A n \in 1..Reports : posts[n] <= 1
NoPostWithoutOccurrence == \A n \in 1..Reports : posts[n] > 0 => n <= number
\* A new occurrence needs the one before it to have been reported fine or dropped.
UnknownEndsNothing == number <= fines + 1
====
