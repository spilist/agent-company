---- MODULE Correction ----
EXTENDS Naturals, FiniteSets
CONSTANTS Sessions, Fence, Durable
VARIABLES latest, route, owed, obligated, held, reported, reportedOwed, reportedHeld
vars == <<latest, route, owed, obligated, held, reported, reportedOwed, reportedHeld>>
Init == /\ latest = 0 /\ route = 1 /\ owed = [s \in Sessions |-> 0]
        /\ obligated = [s \in Sessions |-> 0] /\ held = [s \in Sessions |-> 0] /\ reported = FALSE
        /\ reportedOwed = 0 /\ reportedHeld = 0
Amend == /\ latest = 0 /\ latest' = 1
         /\ owed' = [owed EXCEPT ![route] = 1] /\ obligated' = [obligated EXCEPT ![route] = 1]
         /\ UNCHANGED <<route, held, reported, reportedOwed, reportedHeld>>
Reassign == \E s \in Sessions : /\ s # route /\ route' = s
    /\ owed' = (IF Durable THEN [owed EXCEPT ![s] = latest] ELSE [x \in Sessions |-> IF x = s THEN latest ELSE 0])
    /\ obligated' = [obligated EXCEPT ![s] = latest]
    /\ UNCHANGED <<latest, held, reported, reportedOwed, reportedHeld>>
Receive == \E s \in Sessions : /\ owed[s] > held[s]
    /\ held' = [held EXCEPT ![s] = owed[s]]
    /\ UNCHANGED <<latest, route, owed, obligated, reported, reportedOwed, reportedHeld>>
Report == /\ ~reported /\ (Fence => held[route] >= owed[route])
    /\ reported' = TRUE /\ reportedOwed' = owed[route] /\ reportedHeld' = held[route]
    /\ UNCHANGED <<latest, route, owed, obligated, held>>
Next == Amend \/ Reassign \/ Receive \/ Report
Spec == Init /\ [][Next]_vars
ReportSafe == ~reported \/ reportedHeld >= reportedOwed
OutstandingVisible == \A s \in Sessions : obligated[s] <= held[s] \/ owed[s] >= obligated[s]
====
