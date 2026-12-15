---- MODULE Schedule ----
EXTENDS Naturals, ScheduleRules

\* One periodic device, its due times and the controller. Due and ShouldStart come
\* from the Lean definition. The clock advances, the controller starts a due device
\* whose last run finished, finishes a started run and advances the next due, and
\* duplicate records arrive at any time. A restarted controller keeps only what it
\* stored; a crash loses a started-but-unfinished run only in the volatile fault.
\* Fault names a deliberately broken variant; "none" is the implementation.
CONSTANTS Ticks, Restarts, Fault

VARIABLES report, posted, received, required
episode == <<report, posted, received, required>>
VARIABLES clock, nextDue, dangling, danglingDue, starts, finished, restarts
vars == <<clock, nextDue, dangling, danglingDue, starts, finished, restarts, episode>>

Init == /\ report = 1
        /\ posted = [r \in 1..2 |-> 0]
        /\ received = {}
        /\ required = {}
        /\ clock = 0
        /\ nextDue = 1
        /\ dangling = FALSE
        /\ danglingDue = 0
        /\ starts = [d \in 1..Ticks |-> 0]
        /\ finished = {}
        /\ restarts = 0

Tick == /\ clock < Ticks
        /\ clock' = clock + 1
        /\ UNCHANGED <<report, posted, received, required, nextDue, dangling, danglingDue, starts, finished, restarts>>

DueNow == Due(clock, nextDue)

CanStart == IF Fault = "early_fires"
            THEN TRUE
            ELSE ShouldStart(DueNow, dangling) \/ (Fault = "double_starts" /\ DueNow)

Start == /\ CanStart
         /\ starts' = [starts EXCEPT ![nextDue] = @ + 1]
         /\ dangling' = TRUE
         /\ danglingDue' = nextDue
         /\ UNCHANGED <<report, posted, received, required, clock, nextDue, finished, restarts>>

\* A duplicate record of the same due never creates a second run: the run key
\* already names it, so the store keeps one row and the count does not move.
Duplicate == /\ nextDue \in finished \/ (dangling /\ danglingDue = nextDue)
             /\ UNCHANGED vars

\* Each sample can see the same outstanding report, paused or without a route.
Sample(paused, routed) ==
    LET eligible == report <= 2 /\ ~paused /\ routed
        tell == IF eligible THEN posted[report] = 0 \/ Fault = "repeat_notice" ELSE FALSE
    IN /\ posted' = IF tell THEN [posted EXCEPT ![report] = @ + 1] ELSE posted
       /\ required' = IF eligible THEN required \cup {report} ELSE required
       /\ UNCHANGED <<report, received>>

Receipt == /\ report <= 2 /\ posted[report] > 0
           /\ received' = received \cup {report}
           /\ UNCHANGED <<clock, nextDue, dangling, danglingDue, starts, finished, restarts, report, posted, required>>

Assess == /\ report <= 2
          /\ report' = report + 1
          /\ UNCHANGED <<clock, nextDue, dangling, danglingDue, starts, finished, restarts, received, posted, required>>

Finish == /\ dangling
          /\ \E paused, routed \in BOOLEAN : Sample(paused, routed)
          /\ finished' = finished \cup {danglingDue}
          /\ dangling' = FALSE
          /\ nextDue' = IF Fault = "never_advances"
                       THEN nextDue
                       ELSE NextDue(clock, 2)
          /\ danglingDue' = 0
          /\ UNCHANGED <<clock, starts, restarts>>

RestartController == /\ restarts < Restarts
                     /\ restarts' = restarts + 1
                     /\ UNCHANGED <<report, posted, received, required, clock, nextDue, dangling, danglingDue, starts, finished>>

\* A crash that loses the started marker is the volatile fault; the implementation
\* keeps it, so a restarted controller still sees the dangling run as uncertain.
RestartVolatile == /\ restarts < Restarts
                   /\ Fault = "volatile_dangling"
                   /\ restarts' = restarts + 1
                   /\ dangling' = FALSE
                   /\ UNCHANGED <<report, posted, received, required, clock, nextDue, danglingDue, starts, finished>>

Next == Receipt \/ Assess \/ Tick \/ Start \/ Duplicate \/ Finish \/ RestartController \/ RestartVolatile
Spec == Init /\ [][Next]_vars

\* A due time runs at most once, however often its record is duplicated.
NoDoubleRun == \A d \in 1..Ticks : starts[d] <= 1
\* A run starts only at or after its due time.
NoRunWithoutDue == \A d \in 1..Ticks : starts[d] > 0 => d <= clock
\* A finished due has moved the next due past it.
NextDueAdvances == \A d \in finished : nextDue > d
\* A dangling run is still a run and is not yet finished.
UncertainVisible == dangling => (danglingDue \in 1..Ticks /\ danglingDue \notin finished)
OneNotice == \A r \in 1..2 : posted[r] = (IF r \in required THEN 1 ELSE 0)
====
