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
CONSTANTS Quiets, Ticks, Fault

VARIABLES quiet, calm, quiets, longs, unseen, active, number, ends, last, posts, ticks
vars == <<quiet, calm, quiets, longs, unseen, active, number, ends, last, posts, ticks>>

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

GoQuiet == /\ quiet = "reporting" /\ quiets < Quiets
           /\ quiet' = "brief"
           /\ quiets' = quiets + 1
           /\ UNCHANGED <<calm, longs, unseen, active, number, ends, last, posts, ticks>>

\* The silence passes the stated time; until the controller looks, nothing records it.
Last == /\ quiet = "brief"
        /\ quiet' = "long"
        /\ longs' = longs + 1
        /\ unseen' = TRUE
        /\ UNCHANGED <<calm, quiets, active, number, ends, last, posts, ticks>>

\* The returned reporter has now reported for the settle time.
Calm == /\ quiet = "reporting" /\ ~calm
        /\ calm' = TRUE
        /\ UNCHANGED <<quiet, quiets, longs, unseen, active, number, ends, last, posts, ticks>>

Rule(silent, lasted, settled) ==
  CASE Fault = "brief_begins" /\ ~active /\ silent -> "begin"
    [] Fault = "unsettled_ends" /\ active /\ ~silent -> "finish"
    [] Fault = "never_ends" /\ Outage(active, silent, lasted, settled) = "finish" -> "none"
    [] OTHER -> Outage(active, silent, lasted, settled)

\* One settling of what the controller sees: the record after it and the post that goes with it.
Settle(silent, lasted, settled) ==
  LET rule == Rule(silent, lasted, settled)
      open == CASE rule = "begin" -> TRUE [] rule = "finish" -> FALSE [] OTHER -> active
      n == IF rule = "begin" THEN number + 1 ELSE number
  IN /\ active' = open
     /\ number' = n
     /\ ends' = IF active /\ ~silent /\ settled THEN ends + 1 ELSE ends
     /\ last' = <<silent, settled>>
     /\ unseen' = IF silent /\ lasted THEN FALSE ELSE unseen
     /\ posts' = IF open /\ (Fault = "unkeyed" \/ posts[n] = 0) THEN [posts EXCEPT ![n] = @ + 1] ELSE posts

Tick == /\ ticks < Ticks
        /\ ticks' = ticks + 1
        /\ Settle(quiet # "reporting", quiet = "long", calm)
        /\ UNCHANGED <<quiet, calm, quiets, longs>>

Return == /\ quiet # "reporting"
          /\ quiet' = "reporting"
          /\ calm' = FALSE
          /\ IF Fault = "return_first"
             THEN UNCHANGED <<unseen, active, number, ends, last, posts>>
             ELSE Settle(TRUE, quiet = "long", FALSE)
          /\ UNCHANGED <<quiets, longs, ticks>>

\* A restarted controller keeps the record and the comments and nothing else.
Restart == UNCHANGED vars

Next == GoQuiet \/ Last \/ Calm \/ Tick \/ Return \/ Restart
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
====
