---- MODULE Publication ----
EXTENDS Naturals, FiniteSets, TLC, PublicationRules
CONSTANT Publishers
VARIABLES revision, accepted, head, observed, status, basis, previous,
          files, pending, grants, evidence, writeOrigins
vars == <<revision, accepted, head, observed, status, basis, previous,
          files, pending, grants, evidence, writeOrigins>>
None == "none"
Current(p) == basis[p] = revision /\ accepted
Prior(p) == previous[p] = head
Decision(p) == Decide(Current(p), Prior(p), files[p])

Init == /\ revision = 0 /\ accepted = TRUE /\ head = None /\ pending = None
        /\ observed = [p \in Publishers |-> [revision |-> 0, head |-> None]]
        /\ status = [p \in Publishers |-> "new"]
        /\ basis = [p \in Publishers |-> 0]
        /\ previous = [p \in Publishers |-> None]
        /\ files = [p \in Publishers |-> "missing"]
        /\ grants = {} /\ evidence = {} /\ writeOrigins = {}

Observe(p) == /\ observed' = [observed EXCEPT ![p] = [revision |-> revision, head |-> head]]
              /\ UNCHANGED <<revision, accepted, head, status, basis, previous, files, pending, grants, evidence, writeOrigins>>
Draft(p) == /\ status[p] = "new" /\ accepted
            /\ observed[p].revision = revision /\ observed[p].head = head
            /\ status' = [status EXCEPT ![p] = "draft"]
            /\ basis' = [basis EXCEPT ![p] = revision]
            /\ previous' = [previous EXCEPT ![p] = head]
            /\ UNCHANGED <<revision, accepted, head, observed, files, pending, grants, evidence, writeOrigins>>
Prepare(p) == /\ status[p] = "draft" /\ pending = None
              /\ Decide(Current(p), Prior(p), "matching") = "adopt"
              /\ pending' = p /\ status' = [status EXCEPT ![p] = "pending"]
              /\ UNCHANGED <<revision, accepted, head, observed, basis, previous, files, grants, evidence, writeOrigins>>
Write(p) == /\ pending = p /\ Decision(p) = "write"
            /\ files' = [files EXCEPT ![p] = "matching"]
            /\ writeOrigins' = writeOrigins \cup {files[p]}
            /\ UNCHANGED <<revision, accepted, head, observed, status, basis, previous, pending, grants, evidence>>
Finish(p) == /\ pending = p /\ Decision(p) # "write"
             /\ pending' = None
             /\ status' = [status EXCEPT ![p] = Decision(p)]
             /\ head' = IF Decision(p) = "adopt" THEN p ELSE head
             /\ grants' = IF Decision(p) = "adopt" THEN grants \cup {[prior |-> head, next |-> p]} ELSE grants
             /\ evidence' = IF Decision(p) = "adopt" THEN evidence \cup {[current |-> Current(p), prior |-> Prior(p), file |-> files[p]]} ELSE evidence
             /\ UNCHANGED <<revision, accepted, observed, basis, previous, files, writeOrigins>>
Revise == /\ revision = 0 /\ revision' = 1 /\ accepted' = FALSE
          /\ UNCHANGED <<head, observed, status, basis, previous, files, pending, grants, evidence, writeOrigins>>
Accept == /\ ~accepted /\ accepted' = TRUE
          /\ UNCHANGED <<revision, head, observed, status, basis, previous, files, pending, grants, evidence, writeOrigins>>
ExternalEdit(p) == /\ files[p] # "different" /\ files' = [files EXCEPT ![p] = "different"]
                   /\ UNCHANGED <<revision, accepted, head, observed, status, basis, previous, pending, grants, evidence, writeOrigins>>
Restart == UNCHANGED vars
Next == Revise \/ Accept \/ Restart \/ (\E p \in Publishers: Observe(p) \/ Draft(p) \/ Prepare(p) \/ Write(p) \/ Finish(p) \/ ExternalEdit(p))
Spec == Init /\ [][Next]_vars

TypeOK == /\ revision \in 0..1 /\ accepted \in BOOLEAN
          /\ head \in Publishers \cup {None} /\ pending \in Publishers \cup {None}
          /\ files \in [Publishers -> {"missing", "matching", "different"}]
SingleSuccessor == \A a,b \in grants: a.prior = b.prior => a.next = b.next
AdoptionEvidence == \A e \in evidence: e.current /\ e.prior /\ e.file = "matching"
NoOverwrite == writeOrigins \subseteq {"missing"}
====
