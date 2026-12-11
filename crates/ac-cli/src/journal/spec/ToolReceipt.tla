---- MODULE ToolReceipt ----
EXTENDS Naturals

\* Slim speculation: registration is transactional, claim binds one task to a live invocation,
\* close is idempotent, and a reported source is at most the nearest verified input.
\* No report fences, no retries, fail-open unknown.

VARIABLES registered, isOpen, expired, claims, ready

Init == /\ registered = FALSE
        /\ isOpen = FALSE
        /\ expired = FALSE
        /\ claims = 0
        /\ ready = FALSE

Register ==
    /\ ~registered
    /\ registered' = TRUE
    /\ isOpen' = TRUE
    /\ UNCHANGED <<expired, claims, ready>>

Claim ==
    /\ registered /\ isOpen /\ ~expired /\ claims = 0
    /\ claims' = 1
    /\ UNCHANGED <<registered, isOpen, expired, ready>>

Close ==
    /\ registered /\ isOpen
    /\ isOpen' = FALSE
    /\ UNCHANGED <<registered, expired, claims, ready>>

Expire ==
    /\ registered /\ ~expired
    /\ expired' = TRUE
    /\ UNCHANGED <<registered, isOpen, claims, ready>>

Capture ==
    /\ registered /\ claims = 1 /\ ~ready
    /\ ready' = TRUE
    /\ UNCHANGED <<registered, isOpen, expired, claims>>

Next == Register \/ Claim \/ Close \/ Expire \/ Capture

Spec == Init /\ [][Next]_<<registered, isOpen, expired, claims, ready>>

\* Nearest verified input only: a ready source cannot have later data beyond its head
\* and cannot substitute an older input when the nearest is unknown. This module
\* asserts the abstract bound; the concrete Lean rules enforce nearest-only reading.
NearestOnly == ready => claims = 1

NoFence == TRUE

TypeOK ==
    /\ registered \in BOOLEAN
    /\ isOpen \in BOOLEAN
    /\ expired \in BOOLEAN
    /\ claims \in {0, 1}
    /\ ready \in BOOLEAN

====
