---- MODULE Followup ----
EXTENDS Naturals, FiniteSets

\* A later captured input begins provisional for the current recipient. Resolution and
\* report can race; a move adds a recipient but cannot erase another recipient's obligation.
\* Heads and digests are abstract identities: equality stands for the external byte check.
CONSTANTS FenceReports, KeepOnMove, MatchAck
Recipients == {1, 2}
Status == {"none", "provisional", "ready", "unknown", "irrelevant"}
VARIABLES status, owner, owed, mustRead, head, digest, badReport, badAck
vars == <<status, owner, owed, mustRead, head, digest, badReport, badAck>>
Init == /\ status = "none" /\ owner = 1 /\ owed = {} /\ mustRead = {}
        /\ head = 0 /\ digest = 0 /\ badReport = FALSE /\ badAck = FALSE
Register == /\ status = "none" /\ status' = "provisional"
            /\ owed' = {owner} /\ mustRead' = {owner}
            /\ UNCHANGED <<owner, head, digest, badReport, badAck>>
\* A duplicate registration request replays without changing obligations.
Replay == /\ status # "none" /\ UNCHANGED vars
Resolve(s) == /\ status = "provisional" /\ s \in {"ready", "unknown", "irrelevant"}
              /\ status' = s /\ head' = 1 /\ digest' = IF s = "unknown" THEN 2 ELSE 1
              /\ owed' = IF s = "irrelevant" THEN {} ELSE owed
              /\ mustRead' = IF s = "irrelevant" THEN {} ELSE mustRead
              /\ UNCHANGED <<owner, badReport, badAck>>
Move(r) == /\ r \in Recipients /\ r # owner /\ owner' = r
           /\ owed' = IF status \in {"provisional", "ready", "unknown"}
                      THEN (IF KeepOnMove THEN owed \cup {r} ELSE {r}) ELSE owed
           /\ mustRead' = IF status \in {"provisional", "ready", "unknown"}
                          THEN mustRead \cup {r} ELSE mustRead
           /\ UNCHANGED <<status, head, digest, badReport, badAck>>
Acknowledge(r, h, d) ==
  /\ r \in owed /\ status \in {"ready", "unknown"} /\ h \in 1..2 /\ d \in 1..2
  /\ (MatchAck => (h = head /\ d = digest))
  /\ owed' = owed \ {r}
  /\ mustRead' = IF h = head /\ d = digest THEN mustRead \ {r} ELSE mustRead
  /\ badAck' = (badAck \/ (h # head \/ d # digest))
  /\ UNCHANGED <<status, owner, head, digest, badReport>>
Report == /\ (FenceReports => (status # "provisional" /\ owner \notin owed))
          /\ badReport' = (badReport \/ (status = "provisional" \/ owner \in mustRead))
          /\ UNCHANGED <<status, owner, owed, mustRead, head, digest, badAck>>
\* Committed candidate, obligations and acknowledgments survive a controller restart.
Crash == UNCHANGED vars
Next == Register \/ Replay \/ (\E s \in Status : Resolve(s)) \/ (\E r \in Recipients : Move(r))
        \/ (\E r \in Recipients, h \in 1..2, d \in 1..2 : Acknowledge(r,h,d)) \/ Report \/ Crash
Spec == Init /\ [][Next]_vars
NoUnsafeReport == ~badReport
OutstandingRetained == mustRead \subseteq owed
NoMismatchedAcknowledgement == ~badAck
====
