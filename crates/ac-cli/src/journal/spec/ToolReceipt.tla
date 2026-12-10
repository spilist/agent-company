---- MODULE ToolReceipt ----
EXTENDS Naturals, FiniteSets

\* One tool invocation, two work requests, and a separately committed capture. The
\* registration and claim are transactional; a replay has the same request identity.
\* Crashes may interrupt capture but cannot turn an unvalidated prefix into ready input.
CONSTANTS CheckLive, MatchReplay, RequirePair
Tasks == {1, 2}
Payloads == {1, 2}
VARIABLES registered, isOpen, expired, claims, first, invalidClaims, captured, ready, promotionPaired
vars == <<registered, isOpen, expired, claims, first, invalidClaims, captured, ready, promotionPaired>>
Init == /\ registered = FALSE /\ isOpen = FALSE /\ expired = FALSE
        /\ claims = [t \in Tasks |-> 0] /\ first = [t \in Tasks |-> 0]
        /\ invalidClaims = {} /\ captured = FALSE /\ ready = FALSE /\ promotionPaired = FALSE
Register == /\ ~registered /\ registered' = TRUE /\ isOpen' = TRUE
            /\ UNCHANGED <<expired, claims, first, invalidClaims, captured, ready, promotionPaired>>
\* Repeated registration with the identical tool and payload changes nothing; changed payload
\* is refused, so it has no transition. Multiple distinct tasks may share this invocation.
Claim(t, p) ==
  /\ registered
  /\ IF claims[t] = 0
     THEN /\ (~CheckLive \/ (isOpen /\ ~expired))
          /\ claims' = [claims EXCEPT ![t] = p]
          /\ first' = [first EXCEPT ![t] = p]
          /\ invalidClaims' = IF isOpen /\ ~expired THEN invalidClaims ELSE invalidClaims \cup {t}
     ELSE /\ (claims[t] = p \/ ~MatchReplay)
          /\ claims' = [claims EXCEPT ![t] = IF MatchReplay THEN @ ELSE p]
          /\ UNCHANGED <<first, invalidClaims>>
  /\ UNCHANGED <<registered, isOpen, expired, captured, ready, promotionPaired>>
Close == /\ registered /\ isOpen /\ isOpen' = FALSE
         /\ UNCHANGED <<registered, expired, claims, first, invalidClaims, captured, ready, promotionPaired>>
Expire == /\ registered /\ ~expired /\ expired' = TRUE
          /\ UNCHANGED <<registered, isOpen, claims, first, invalidClaims, captured, ready, promotionPaired>>
Capture == /\ registered /\ claims # [t \in Tasks |-> 0] /\ ~captured
           /\ captured' = TRUE
           /\ UNCHANGED <<registered, isOpen, expired, claims, first, invalidClaims, ready, promotionPaired>>
Crash == /\ captured /\ ~ready /\ captured' = FALSE
         /\ UNCHANGED <<registered, isOpen, expired, claims, first, invalidClaims, ready, promotionPaired>>
Promote == /\ captured /\ (IF RequirePair THEN (~isOpen \/ ~expired) ELSE TRUE) /\ ~ready
           /\ ready' = TRUE /\ promotionPaired' = (~isOpen \/ ~expired)
           /\ UNCHANGED <<registered, isOpen, expired, claims, first, invalidClaims, captured>>
Next == Register \/ (\E t \in Tasks, p \in Payloads : Claim(t,p)) \/ Close \/ Expire \/ Capture \/ Crash \/ Promote
Spec == Init /\ [][Next]_vars
ClaimsUseLiveInvocation == invalidClaims = {}
ReplayKeepsOriginal == \A t \in Tasks : claims[t] = first[t]
ReadyWasPaired == ready => (promotionPaired /\ captured)
====
