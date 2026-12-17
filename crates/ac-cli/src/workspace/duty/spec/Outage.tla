---- MODULE Outage ----
EXTENDS Naturals, DutyRules

\* One reporter and the controller; Outage comes from the Lean definition. The reporter goes
\* quiet, its silence may come to last longer than the stated time, it returns, and after it has
\* reported for the settle time it is calm. The controller's clock ticks at any moment, before or
\* after a return, and the controller may restart. A return is one transaction, as in the
\* implementation: what the silence amounted to is settled and told first, then the report is
\* stored. A post is the comment whose identity is the outage's number, written with the record
\* in one transaction; main is assumed to have a conversation. Fault names a deliberately broken
\* variant; "none" is the implementation.
\* Main may end the reporter: it reads the sequence of the reporter's last report from the board, and
\* later asks to end that report. The ending removes the reporter's readings in one transaction only
\* if no report arrived since; without readings the controller sees no silence and the outage ends.
\* version counts stored reports (the rank of the committed observe sequence for this reporter).
\* rows says whether the reporter has readings, seen is the version
\* main read and endedAt the version an ending removed.
CONSTANTS Quiets, Ticks, Reports, Fault

VARIABLES quiet, calm, quiets, longs, unseen, active, number, ends, last, posts, ticks,
          version, rows, seen, endedAt
vars == <<quiet, calm, quiets, longs, unseen, active, number, ends, last, posts, ticks,
          version, rows, seen, endedAt>>
ending == <<version, rows, seen, endedAt>>

Init == /\ quiet = "reporting"
        /\ calm = TRUE
        /\ quiets = 0
        /\ longs = 0
        /\ unseen = FALSE
        /\ active = FALSE
        /\ number = 0
        /\ ends = 0
        /\ last = <<TRUE, FALSE>>
        /\ posts = [n \in 1..Quiets |-> 0]
        /\ ticks = 0
        /\ version = 1
        /\ rows = TRUE
        /\ seen = 0
        /\ endedAt = 0

GoQuiet == /\ quiet = "reporting" /\ quiets < Quiets
           /\ quiet' = "brief"
           /\ quiets' = quiets + 1
           /\ UNCHANGED <<calm, longs, unseen, active, number, ends, last, posts, ticks>>
           /\ UNCHANGED ending

\* The silence passes the stated time; until the controller looks, nothing records it. A reporter
\* without readings shows no silence.
Last == /\ quiet = "brief"
        /\ quiet' = "long"
        /\ longs' = longs + 1
        /\ unseen' = rows
        /\ UNCHANGED <<calm, quiets, active, number, ends, last, posts, ticks>>
        /\ UNCHANGED ending

\* The returned reporter has now reported for the settle time.
Calm == /\ quiet = "reporting" /\ ~calm
        /\ calm' = TRUE
        /\ UNCHANGED <<quiet, quiets, longs, unseen, active, number, ends, last, posts, ticks>>
        /\ UNCHANGED ending

Rule(silent, lasted, settled) ==
  CASE Fault = "brief_begins" /\ ~active /\ silent -> "begin"
    [] Fault = "unsettled_ends" /\ active /\ ~silent -> "finish"
    [] Fault = "never_ends" /\ Outage(active, silent, lasted, settled) = "finish" -> "none"
    [] OTHER -> Outage(active, silent, lasted, settled)

\* One settling of what the controller sees: the record after it and the post that goes with it.
\* told says whether a lasting silence is still waiting to be seen afterwards.
SettleTo(silent, lasted, settled, told) ==
  LET rule == Rule(silent, lasted, settled)
      open == CASE rule = "begin" -> TRUE [] rule = "finish" -> FALSE [] OTHER -> active
      n == IF rule = "begin" THEN number + 1 ELSE number
      posted == IF n = 0 THEN FALSE ELSE posts[n] > 0
      \* Duty.lean proves outage_telling_uses_the_ownerless_fallback.
      notify == Tell(open, posted /\ Fault # "unkeyed", FALSE, TRUE) = "main"
  IN /\ active' = open
     /\ number' = n
     /\ ends' = IF active /\ ~silent /\ settled THEN ends + 1 ELSE ends
     /\ last' = <<silent, settled>>
     /\ unseen' = told
     /\ posts' = IF notify THEN [posts EXCEPT ![n] = @ + 1] ELSE posts

Settle(silent, lasted, settled) == SettleTo(silent, lasted, settled, IF silent /\ lasted THEN FALSE ELSE unseen)

\* With no readings the controller sees the reporter as absent, which ends an open outage.
Tick == /\ ticks < Ticks
        /\ ticks' = ticks + 1
        /\ IF rows THEN Settle(quiet # "reporting", quiet = "long", calm) ELSE Settle(FALSE, FALSE, TRUE)
        /\ UNCHANGED <<quiet, calm, quiets, longs>>
        /\ UNCHANGED ending

\* A report after silence is a new version; with no readings left there is no silence to settle.
Return == /\ quiet # "reporting"
          /\ quiet' = "reporting"
          /\ calm' = FALSE
          /\ IF Fault = "return_first" \/ ~rows
             THEN UNCHANGED <<unseen, active, number, ends, last, posts>>
             ELSE Settle(TRUE, quiet = "long", FALSE)
          /\ version' = version + 1
          /\ rows' = TRUE
          /\ UNCHANGED <<quiets, longs, ticks, seen, endedAt>>

\* A reporter that keeps reporting stores a new version, and its readings again if they were removed.
Report == /\ quiet = "reporting" /\ version < Reports
          /\ version' = version + 1
          /\ rows' = TRUE
          /\ UNCHANGED <<quiet, calm, quiets, longs, unseen, active, number, ends, last, posts, ticks, seen, endedAt>>

\* Main reads the board, at any moment, and keeps the sequence of the last report it saw.
Read == /\ seen' = version
        /\ UNCHANGED <<quiet, calm, quiets, longs, unseen, active, number, ends, last, posts, ticks, version, rows, endedAt>>

\* The ending applies only to the version main read; "unversioned" removes whatever is there. The
\* settling inside it sees the reporter absent, and a silence it removes is never told;
\* "end_unsettled" removes the readings without that settling.
End == /\ rows /\ seen > 0
       /\ Fault = "unversioned" \/ seen = version
       /\ rows' = FALSE
       /\ endedAt' = seen
       /\ IF Fault = "end_unsettled"
          THEN UNCHANGED <<active, number, ends, last, posts>> /\ unseen' = FALSE
          ELSE SettleTo(FALSE, FALSE, TRUE, FALSE)
       /\ UNCHANGED <<quiet, calm, quiets, longs, ticks, version, seen>>

\* A restarted controller keeps the record and the comments and nothing else.
Restart == UNCHANGED vars

Next == GoQuiet \/ Last \/ Calm \/ Tick \/ Return \/ Report \/ Read \/ End \/ Restart
Spec == Init /\ [][Next]_vars

OnePostPerOutage == \A n \in 1..Quiets : posts[n] <= 1
\* Silence that ended before the stated time is no outage and posts nothing.
BriefSilenceIsNoOutage == number <= longs /\ \A n \in 1..Quiets : posts[n] > 0 => n <= number
\* Silence that lasted is seen and told by the time the reporter is back, tick or return first.
LastingSilenceIsTold == /\ quiet = "reporting" => ~unseen
                        /\ \A n \in 1..number : posts[n] = 1
\* A new outage needs the one before it to have ended with the reporter back for the settle time.
OnlySettledReturnEnds == number <= ends + 1
\* Once the controller has seen the reporter back and settled, no outage is left open.
SettledReturnLeavesNothingOpen == (~last[1] /\ last[2]) => ~active
\* An ending never removes a report that arrived after the version main named.
LaterReportKept == version > endedAt => rows
\* A reporter whose readings were ended has no open outage.
EndedLeavesNothingOpen == ~rows => ~active
====
