---- MODULE SerialPublication ----
\* One publication lane feeds the single installation lane. A report holds the lane from its
\* integration through merge; a report parked on a user decision gives the lane back so later
\* reports keep progressing. Bound=FALSE models two in-flight publications; Yield=FALSE models a
\* parked report that keeps the lane.
EXTENDS Naturals, FiniteSets
CONSTANT Bound, Yield, Invalidate
Reports == 1..3
VARIABLES phase, lane, base, main
vars == <<phase, lane, base, main>>

Init == /\ phase = [i \in Reports |-> "queued"]
        /\ lane = 0
        /\ base = [i \in Reports |-> 0]
        /\ main = 0

Begin(i) ==
  /\ phase[i] = "queued"
  /\ (Bound => lane = 0)
  /\ phase' = [phase EXCEPT ![i] = "checking"]
  /\ lane' = i
  /\ UNCHANGED <<base, main>>

Park(i) ==
  /\ phase[i] = "checking"
  /\ phase' = [phase EXCEPT ![i] = "decision"]
  /\ lane' = IF Yield THEN 0 ELSE i
  /\ UNCHANGED <<base, main>>

Resume(i) ==
  /\ phase[i] = "decision"
  /\ lane = 0
  /\ phase' = [phase EXCEPT ![i] = "checking"]
  /\ lane' = i
  /\ UNCHANGED <<base, main>>

Check(i) ==
  /\ phase[i] = "checking"
  /\ lane = i
  /\ phase' = [phase EXCEPT ![i] = "ready"]
  /\ base' = [base EXCEPT ![i] = main]
  /\ UNCHANGED <<lane, main>>

Fail(i) ==
  /\ phase[i] \in {"checking", "ready"}
  /\ lane = i
  /\ phase' = [phase EXCEPT ![i] = IF Invalidate \/ @ = "checking" THEN "queued" ELSE @]
  /\ lane' = 0
  /\ UNCHANGED <<base, main>>

Merge(i) ==
  /\ phase[i] = "ready"
  /\ lane = i
  /\ base[i] = main
  /\ phase' = [phase EXCEPT ![i] = "done"]
  /\ main' = i
  /\ lane' = 0
  /\ UNCHANGED <<base>>

Next == \E i \in Reports : Begin(i) \/ Park(i) \/ Resume(i) \/ Check(i) \/ Fail(i) \/ Merge(i)
Spec == Init /\ [][Next]_vars
OnePublication == \A i \in Reports : phase[i] \in {"checking", "ready"} => lane = i
ParkedNotHolding == \A i \in Reports : phase[i] = "decision" => lane # i
====
