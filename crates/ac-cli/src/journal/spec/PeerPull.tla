---- MODULE PeerPull ----
EXTENDS FiniteSets, Naturals
\* One ready basis. The assignment receipt, take and report may all be lost
\* in transit. A caller can see the assigned route again after reconnecting.
CONSTANT Fence
Peers == {"a", "b"}
None == "none"
VARIABLES seen, owner, phase, offline, started
vars == <<seen, owner, phase, offline, started>>

Init == /\ seen = {} /\ owner = None /\ phase = "ready"
        /\ offline = {} /\ started = {}
Read(p) == /\ p \notin offline /\ phase = "ready" /\ owner = None
           /\ seen' = seen \cup {p}
           /\ UNCHANGED <<owner, phase, offline, started>>
\* A successful assignment revises the task, invalidating every old basis.
Assign(p) == /\ p \in seen /\ (Fence => owner = None)
             /\ owner' = p /\ phase' = "ready"
             /\ seen' = seen \ {p}
             /\ UNCHANGED <<offline, started>>
Take(p) == /\ p \notin offline /\ owner = p /\ phase = "ready"
           /\ started' = started \cup {p} /\ phase' = "running"
           /\ UNCHANGED <<seen, owner, offline>>
Report(p) == /\ p \notin offline /\ owner = p /\ phase = "running"
             /\ phase' = "reported"
             /\ UNCHANGED <<seen, owner, offline, started>>
Network == /\ offline' \in SUBSET Peers
           /\ UNCHANGED <<seen, owner, phase, started>>
Next == Network \/ (\E p \in Peers : Read(p) \/ Assign(p) \/ Take(p) \/ Report(p))
OneStarter == Cardinality(started) <= 1
ReportHasOwner == phase = "reported" => started = {owner}
Spec == Init /\ [][Next]_vars
====
