---- MODULE Outage ----
EXTENDS Naturals, DutyRules

\* One reporter and the controller; Outage comes from the Lean definition. The reporter goes
\* quiet, its silence may come to last longer than the stated time, and it returns. The
\* controller's clock ticks at any moment, before or after the return, and the controller may
\* restart. A return is one transaction, as in the implementation: what the silence amounted to
\* is settled and told first, then the new report ends the outage. A post is the comment whose
\* identity is the outage's number, written with the record in one transaction. Fault names a
\* deliberately broken variant; "none" is the implementation.
CONSTANTS Quiets, Ticks, Fault

VARIABLES quiet, quiets, longs, active, number, posts, ticks
vars == <<quiet, quiets, longs, active, number, posts, ticks>>

Init == /\ quiet = "reporting"
        /\ quiets = 0
        /\ longs = 0
        /\ active = FALSE
        /\ number = 0
        /\ posts = [n \in 1..Quiets |-> 0]
        /\ ticks = 0

GoQuiet == /\ quiet = "reporting" /\ quiets < Quiets
           /\ quiet' = "brief"
           /\ quiets' = quiets + 1
           /\ UNCHANGED <<longs, active, number, posts, ticks>>

Last == /\ quiet = "brief"
        /\ quiet' = "long"
        /\ longs' = longs + 1
        /\ UNCHANGED <<quiets, active, number, posts, ticks>>

Rule(silent, lasted) == IF Fault = "brief_begins" /\ ~active /\ silent THEN "begin"
                        ELSE Outage(active, silent, lasted)

\* What one settling does, from the record and what is seen: the record after it and its posts.
Opened(silent, lasted) == CASE Rule(silent, lasted) = "begin" -> TRUE
                            [] Rule(silent, lasted) = "finish" -> FALSE
                            [] OTHER -> active
Numbered(silent, lasted) == IF Rule(silent, lasted) = "begin" THEN number + 1 ELSE number
Told(open, n, written) ==
  IF open /\ (Fault = "unkeyed" \/ written[n] = 0) THEN [written EXCEPT ![n] = @ + 1] ELSE written

Tick == /\ ticks < Ticks
        /\ ticks' = ticks + 1
        /\ active' = Opened(quiet # "reporting", quiet = "long")
        /\ number' = Numbered(quiet # "reporting", quiet = "long")
        /\ posts' = Told(active', number', posts)
        /\ UNCHANGED <<quiet, quiets, longs>>

Return == /\ quiet # "reporting"
          /\ quiet' = "reporting"
          /\ LET open == IF Fault = "return_first" THEN active ELSE Opened(TRUE, quiet = "long")
                 n == IF Fault = "return_first" THEN number ELSE Numbered(TRUE, quiet = "long")
             IN /\ number' = n
                /\ posts' = Told(open, n, posts)
                /\ active' = FALSE
          /\ UNCHANGED <<quiets, longs, ticks>>

\* A restarted controller keeps the record and the comments and nothing else.
Restart == UNCHANGED vars

Next == GoQuiet \/ Last \/ Tick \/ Return \/ Restart
Spec == Init /\ [][Next]_vars

OnePostPerOutage == \A n \in 1..Quiets : posts[n] <= 1
\* Silence that ended before the stated time is no outage and posts nothing.
BriefSilenceIsNoOutage == number <= longs /\ \A n \in 1..Quiets : posts[n] > 0 => n <= number
\* Silence that lasted is an outage that main was told of, whichever came first, tick or return.
LastingSilenceIsTold == quiet = "reporting" => number = longs /\ \A n \in 1..number : posts[n] = 1
====
