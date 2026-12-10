---- MODULE FollowupCompaction ----
EXTENDS Naturals

\* One task and one recipient; each fully acknowledged row may be compacted once.
\* The durable count represents retained unknown history and requires an exact new ack.
CONSTANTS RequireRowAck, MatchSummaryAck, FenceCount
VARIABLES rowPresent, rowAck, count, summaryAck, badCompaction, badAck, badReport
vars == <<rowPresent, rowAck, count, summaryAck, badCompaction, badAck, badReport>>
Init == /\ rowPresent = TRUE /\ rowAck = FALSE /\ count = 0 /\ summaryAck = 0
        /\ badCompaction = FALSE /\ badAck = FALSE /\ badReport = FALSE
AckRow == /\ rowPresent /\ ~rowAck /\ rowAck' = TRUE
          /\ UNCHANGED <<rowPresent, count, summaryAck, badCompaction, badAck, badReport>>
Compact == /\ rowPresent /\ count < 2 /\ (RequireRowAck => rowAck)
           /\ rowPresent' = FALSE /\ count' = count + 1
           /\ badCompaction' = (badCompaction \/ ~rowAck)
           /\ UNCHANGED <<rowAck, summaryAck, badAck, badReport>>
NewRow == /\ ~rowPresent /\ count < 2 /\ rowPresent' = TRUE /\ rowAck' = FALSE
          /\ UNCHANGED <<count, summaryAck, badCompaction, badAck, badReport>>
AckSummary(n) == /\ n \in 0..2 /\ (MatchSummaryAck => n = count)
                 /\ summaryAck' = n /\ badAck' = (badAck \/ n # count)
                 /\ UNCHANGED <<rowPresent, rowAck, count, badCompaction, badReport>>
Report == /\ (FenceCount => count = summaryAck)
          /\ badReport' = (badReport \/ count # summaryAck)
          /\ UNCHANGED <<rowPresent, rowAck, count, summaryAck, badCompaction, badAck>>
Crash == UNCHANGED vars
Next == AckRow \/ Compact \/ NewRow \/ (\E n \in 0..2 : AckSummary(n)) \/ Report \/ Crash
Spec == Init /\ [][Next]_vars
OnlyAcknowledgedRowsCompacted == ~badCompaction
SummaryAckWasExact == ~badAck
ReportSawCurrentCount == ~badReport
====
