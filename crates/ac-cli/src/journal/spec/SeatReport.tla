---- MODULE SeatReport ----
EXTENDS Naturals
\* A seat may open before another owner takes and reports. Registration and
\* assignment are separate; the report leaves the observed revision unchanged.
CONSTANT Fence
VARIABLES registered, phase, owner, revision, reported
vars == <<registered, phase, owner, revision, reported>>
Init == /\ registered = FALSE /\ phase = "ready" /\ owner = "main" /\ revision = 0 /\ reported = FALSE
Register == /\ ~registered /\ registered' = TRUE /\ UNCHANGED <<phase, owner, revision, reported>>
Take == /\ owner = "main" /\ phase = "ready" /\ phase' = "running"
        /\ UNCHANGED <<registered, owner, revision, reported>>
Report == /\ phase = "running" /\ phase' = "reported" /\ reported' = TRUE
          /\ UNCHANGED <<registered, owner, revision>>
Assign == /\ owner = "main" /\ registered /\ (Fence => phase = "ready")
          /\ owner' = "seat" /\ phase' = "ready" /\ revision' = revision + 1
          /\ UNCHANGED <<registered, reported>>
Next == Register \/ Take \/ Report \/ Assign
ReportPreserved == reported => phase = "reported" /\ owner = "main" /\ revision = 0
Spec == Init /\ [][Next]_vars
====
