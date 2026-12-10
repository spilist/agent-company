---- MODULE Correction ----
EXTENDS Naturals, FiniteSets
\* One correction version, two sessions. Reserve records held before the ordinary send;
\* seen confirms it, 409 rolls it back, a hook claim confirms atomically, and an explicit
\* hand acknowledgement after reservation survives a later refusal.
CONSTANTS Sessions, Fence, Durable, InflightFence, PreserveManual
VARIABLES latest, route, owed, obligated, held, confirmed, prior, wire, manual,
          reported, reportedOwed, reportedConfirmed
vars == <<latest, route, owed, obligated, held, confirmed, prior, wire, manual,
          reported, reportedOwed, reportedConfirmed>>
Init == /\ latest = 0 /\ route = 1 /\ owed = [s \in Sessions |-> 0]
        /\ obligated = [s \in Sessions |-> 0] /\ held = [s \in Sessions |-> 0]
        /\ confirmed = [s \in Sessions |-> 0] /\ prior = [s \in Sessions |-> 0]
        /\ wire = [s \in Sessions |-> FALSE] /\ manual = [s \in Sessions |-> 0]
        /\ reported = FALSE /\ reportedOwed = 0 /\ reportedConfirmed = 0
Amend == /\ latest = 0 /\ latest' = 1
         /\ owed' = [owed EXCEPT ![route] = 1] /\ obligated' = [obligated EXCEPT ![route] = 1]
         /\ UNCHANGED <<route, held, confirmed, prior, wire, manual, reported, reportedOwed, reportedConfirmed>>
Reassign == \E s \in Sessions : /\ s # route /\ route' = s
    /\ owed' = (IF Durable THEN [owed EXCEPT ![s] = latest] ELSE [x \in Sessions |-> IF x = s THEN latest ELSE 0])
    /\ obligated' = [obligated EXCEPT ![s] = latest]
    /\ UNCHANGED <<latest, held, confirmed, prior, wire, manual, reported, reportedOwed, reportedConfirmed>>
Reserve == \E s \in Sessions : /\ ~wire[s] /\ held[s] < owed[s]
    /\ prior' = [prior EXCEPT ![s] = held[s]] /\ held' = [held EXCEPT ![s] = owed[s]]
    /\ wire' = [wire EXCEPT ![s] = TRUE]
    /\ UNCHANGED <<latest, route, owed, obligated, confirmed, manual, reported, reportedOwed, reportedConfirmed>>
Seen == \E s \in Sessions : /\ wire[s] /\ confirmed' = [confirmed EXCEPT ![s] = held[s]]
    /\ wire' = [wire EXCEPT ![s] = FALSE]
    /\ UNCHANGED <<latest, route, owed, obligated, held, prior, manual, reported, reportedOwed, reportedConfirmed>>
Refuse == \E s \in Sessions : /\ wire[s]
    /\ held' = [held EXCEPT ![s] = IF PreserveManual /\ manual[s] >= held[s] THEN held[s] ELSE prior[s]]
    /\ wire' = [wire EXCEPT ![s] = FALSE]
    /\ UNCHANGED <<latest, route, owed, obligated, confirmed, prior, manual, reported, reportedOwed, reportedConfirmed>>
Hook == \E s \in Sessions : /\ ~wire[s] /\ held[s] < owed[s]
    /\ held' = [held EXCEPT ![s] = owed[s]] /\ confirmed' = [confirmed EXCEPT ![s] = owed[s]]
    /\ UNCHANGED <<latest, route, owed, obligated, prior, wire, manual, reported, reportedOwed, reportedConfirmed>>
HandAck == \E s \in Sessions : /\ owed[s] > manual[s]
    /\ manual' = [manual EXCEPT ![s] = owed[s]] /\ held' = [held EXCEPT ![s] = owed[s]]
    /\ confirmed' = [confirmed EXCEPT ![s] = owed[s]]
    /\ UNCHANGED <<latest, route, owed, obligated, prior, wire, reported, reportedOwed, reportedConfirmed>>
Report == /\ ~reported /\ (Fence => held[route] >= owed[route])
    /\ (InflightFence => confirmed[route] >= owed[route])
    /\ reported' = TRUE /\ reportedOwed' = owed[route] /\ reportedConfirmed' = confirmed[route]
    /\ UNCHANGED <<latest, route, owed, obligated, held, confirmed, prior, wire, manual>>
Next == Amend \/ Reassign \/ Reserve \/ Seen \/ Refuse \/ Hook \/ HandAck \/ Report
Spec == Init /\ [][Next]_vars
ReportSafe == ~reported \/ reportedConfirmed >= reportedOwed
OutstandingVisible == \A s \in Sessions : obligated[s] <= confirmed[s] \/ owed[s] >= obligated[s]
ManualSurvives == \A s \in Sessions : manual[s] <= held[s]
====
