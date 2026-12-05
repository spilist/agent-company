---- MODULE Publication ----
EXTENDS Naturals, FiniteSets, TLC, PublicationRules
CONSTANT Publishers
VARIABLES revision, accepted, messages, head, observed, status, basis, previous,
          coverage, authority, content, reviewContent, files, pending, adoptions, evidence, writeOrigins
vars == <<revision, accepted, messages, head, observed, status, basis, previous,
          coverage, authority, content, reviewContent, files, pending, adoptions, evidence, writeOrigins>>
None == "none"
Current(p) == basis[p] = revision /\ accepted
Prior(p) == previous[p] = head
Covered(p) == coverage[p] = messages
Reviewed(p) == reviewContent[p] = content[p]
Decision(p) == Decide(Current(p), Prior(p), Covered(p), authority[p], Reviewed(p), files[p])

Init == /\ revision = 0 /\ accepted = TRUE /\ messages = 0 /\ head = None /\ pending = None
        /\ observed = [p \in Publishers |-> [revision |-> 0, messages |-> 0, head |-> None]]
        /\ status = [p \in Publishers |-> "new"]
        /\ basis = [p \in Publishers |-> 0]
        /\ previous = [p \in Publishers |-> None]
        /\ coverage = [p \in Publishers |-> 0]
        /\ authority = [p \in Publishers |-> TRUE]
        /\ content = [p \in Publishers |-> 0]
        /\ reviewContent = [p \in Publishers |-> 2]
        /\ files = [p \in Publishers |-> "missing"]
        /\ adoptions = {} /\ evidence = {} /\ writeOrigins = {}

Observe(p) == /\ observed' = [observed EXCEPT ![p] = [revision |-> revision, messages |-> messages, head |-> head]]
              /\ UNCHANGED <<revision, accepted, messages, head, status, basis, previous, coverage, authority, content, reviewContent, files, pending, adoptions, evidence, writeOrigins>>
Draft(p) == /\ status[p] = "new" /\ accepted
            /\ observed[p].revision = revision /\ observed[p].messages = messages /\ observed[p].head = head
            /\ status' = [status EXCEPT ![p] = "draft"]
            /\ basis' = [basis EXCEPT ![p] = revision]
            /\ coverage' = [coverage EXCEPT ![p] = messages]
            /\ previous' = [previous EXCEPT ![p] = head]
            /\ UNCHANGED <<revision, accepted, messages, head, observed, authority, content, reviewContent, files, pending, adoptions, evidence, writeOrigins>>
Review(p) == /\ status[p] = "draft"
             /\ reviewContent' = [reviewContent EXCEPT ![p] = content[p]]
             /\ UNCHANGED <<revision, accepted, messages, head, observed, status, basis, previous, coverage, authority, content, files, pending, adoptions, evidence, writeOrigins>>
ReplaceDraft(p) == /\ status[p] = "draft" /\ content[p] = 0
                   /\ content' = [content EXCEPT ![p] = 1]
                   /\ UNCHANGED <<revision, accepted, messages, head, observed, status, basis, previous, coverage, authority, reviewContent, files, pending, adoptions, evidence, writeOrigins>>
Prepare(p) == /\ status[p] = "draft" /\ pending = None
              /\ Decide(Current(p), Prior(p), Covered(p), authority[p], Reviewed(p), "matching") = "adopt"
              /\ pending' = p /\ status' = [status EXCEPT ![p] = "pending"]
              /\ UNCHANGED <<revision, accepted, messages, head, observed, basis, previous, coverage, authority, content, reviewContent, files, adoptions, evidence, writeOrigins>>
LegacyPending(p) == /\ status[p] = "new" /\ pending = None
                    /\ status' = [status EXCEPT ![p] = "pending"] /\ pending' = p
                    /\ basis' = [basis EXCEPT ![p] = revision]
                    /\ previous' = [previous EXCEPT ![p] = head]
                    /\ coverage' = [coverage EXCEPT ![p] = 2]
                    /\ reviewContent' = [reviewContent EXCEPT ![p] = content[p]]
                    /\ files' = [files EXCEPT ![p] = "matching"]
                    /\ UNCHANGED <<revision, accepted, messages, head, observed, authority, content, adoptions, evidence, writeOrigins>>
Write(p) == /\ pending = p /\ Decision(p) = "write"
            /\ files' = [files EXCEPT ![p] = "matching"]
            /\ writeOrigins' = writeOrigins \cup {files[p]}
            /\ UNCHANGED <<revision, accepted, messages, head, observed, status, basis, previous, coverage, authority, content, reviewContent, pending, adoptions, evidence>>
Finish(p) == /\ pending = p /\ Decision(p) # "write"
             /\ pending' = None
             /\ status' = [status EXCEPT ![p] = Decision(p)]
             /\ head' = IF Decision(p) = "adopt" THEN p ELSE head
             /\ adoptions' = IF Decision(p) = "adopt" THEN adoptions \cup {[prior |-> head, next |-> p]} ELSE adoptions
             /\ evidence' = IF Decision(p) = "adopt" THEN evidence \cup {[current |-> Current(p), prior |-> Prior(p), covered |-> Covered(p), authorized |-> authority[p], reviewed |-> Reviewed(p), file |-> files[p]]} ELSE evidence
             /\ UNCHANGED <<revision, accepted, messages, observed, basis, previous, coverage, authority, content, reviewContent, files, writeOrigins>>
Revise == /\ revision = 0 /\ revision' = 1 /\ accepted' = FALSE
          /\ UNCHANGED <<messages, head, observed, status, basis, previous, coverage, authority, content, reviewContent, files, pending, adoptions, evidence, writeOrigins>>
Accept == /\ ~accepted /\ accepted' = TRUE
          /\ UNCHANGED <<revision, messages, head, observed, status, basis, previous, coverage, authority, content, reviewContent, files, pending, adoptions, evidence, writeOrigins>>
Message == /\ messages = 0 /\ messages' = 1
           /\ UNCHANGED <<revision, accepted, head, observed, status, basis, previous, coverage, authority, content, reviewContent, files, pending, adoptions, evidence, writeOrigins>>
Revoke(p) == /\ authority[p] /\ authority' = [authority EXCEPT ![p] = FALSE]
             /\ UNCHANGED <<revision, accepted, messages, head, observed, status, basis, previous, coverage, content, reviewContent, files, pending, adoptions, evidence, writeOrigins>>
ExternalEdit(p) == /\ files[p] # "different" /\ files' = [files EXCEPT ![p] = "different"]
                   /\ UNCHANGED <<revision, accepted, messages, head, observed, status, basis, previous, coverage, authority, content, reviewContent, pending, adoptions, evidence, writeOrigins>>
Restart == UNCHANGED vars
Next == Revise \/ Accept \/ Message \/ Restart \/ (\E p \in Publishers: Observe(p) \/ Draft(p) \/ Review(p) \/ ReplaceDraft(p) \/ Prepare(p) \/ LegacyPending(p) \/ Write(p) \/ Finish(p) \/ Revoke(p) \/ ExternalEdit(p))
Spec == Init /\ [][Next]_vars

TypeOK == /\ revision \in 0..1 /\ messages \in 0..1 /\ accepted \in BOOLEAN
          /\ head \in Publishers \cup {None} /\ pending \in Publishers \cup {None}
          /\ authority \in [Publishers -> BOOLEAN]
          /\ coverage \in [Publishers -> 0..2] /\ reviewContent \in [Publishers -> 0..2]
          /\ files \in [Publishers -> {"missing", "matching", "different"}]
SingleSuccessor == \A a,b \in adoptions: a.prior = b.prior => a.next = b.next
AdoptionEvidence == \A e \in evidence: e.current /\ e.prior /\ e.covered /\ e.authorized /\ e.reviewed /\ e.file = "matching"
NoOverwrite == writeOrigins \subseteq {"missing"}
====
