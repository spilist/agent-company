---- MODULE Perf ----
EXTENDS Naturals
\* Each confirmed slowdown opens one task by an ordinary keyed request. A tick reads the
\* receipts and asks again. The reply, or the asking process, can be lost at any point.
CONSTANT Fault
VARIABLES written, asked, tasks
vars == <<written, asked, tasks>>
Samples == 1..3
Init == /\ written = 0 /\ asked = 0 /\ tasks = [i \in Samples |-> 0]
Append == /\ written < 3 /\ written' = written + 1 /\ UNCHANGED <<asked, tasks>>
Read(i) == /\ asked = 0 /\ i <= written /\ tasks[i] = 0
           /\ asked' = i /\ UNCHANGED <<written, tasks>>
\* A request can commit again after a lost reply. The committed key replays.
Commit == /\ asked > 0
          /\ tasks' = IF tasks[asked] = 0 \/ Fault = "newKey"
                      THEN [tasks EXCEPT ![asked] = @ + 1] ELSE tasks
          /\ asked' \in {0, asked} /\ UNCHANGED written
Crash == /\ asked > 0 /\ asked' = 0 /\ UNCHANGED <<written, tasks>>
Next == Append \/ (\E i \in Samples : Read(i)) \/ Commit \/ Crash
\* Eventually the controller stays up and main is available long enough to commit.
Spec == Init /\ [][Next]_vars
        /\ \A i \in Samples : SF_vars(Read(i)) /\ SF_vars(Commit /\ asked = i)
Unique == \A i \in Samples : tasks[i] <= 1
OnlyMeasured == \A i \in Samples : tasks[i] > 0 => i <= written
Delivered == \A i \in Samples : (written >= i) ~> (tasks[i] > 0)
====
