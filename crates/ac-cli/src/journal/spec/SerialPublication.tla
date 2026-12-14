---- MODULE SerialPublication ----
\* One publication lane feeds the single installation lane. A report holds the lane from its
\* integration through merge; a report parked on a decision gives the lane back so later reports
\* keep progressing. A decision applies to the integration on the base it was parked on: when main
\* moves past that base, an unheld parked report re-enters the lane for a new integration, and at
\* most one re-entered report awaits a choice on the current base.
\* Bound=FALSE models two in-flight publications; Yield=FALSE a parked report that keeps the lane;
\* Invalidate=FALSE a failed final check that stays ready; Rebase=FALSE a parked report that waits
\* for its stale base forever; Fresh=FALSE an approval reused on another base; Limit=FALSE every
\* stale report re-entering on the same base.
EXTENDS Integers, FiniteSets
CONSTANT Bound, Yield, Invalidate, Rebase, Fresh, Limit
Reports == 1..4
\* hold marks a report with a commander hold, an unanswered question or a recorded refusal. It is
\* fixed per behavior: a lifted hold may legitimately let a second re-entered report await.
VARIABLES phase, lane, base, main, parkBase, approved, hold, requeued
vars == <<phase, lane, base, main, parkBase, approved, hold, requeued>>

Init == /\ phase = [i \in Reports |-> "queued"]
        /\ lane = 0
        /\ base = [i \in Reports |-> 0]
        /\ main = 0
        /\ parkBase = [i \in Reports |-> 0]
        /\ approved = [i \in Reports |-> -1]
        /\ hold \in [Reports -> BOOLEAN]
        /\ requeued = [i \in Reports |-> FALSE]

\* Integer approvals: -1 is none, otherwise the base whose integration was approved.
Approved(i) == IF Fresh THEN approved[i] = main ELSE approved[i] >= 0
Decided(i) == approved[i] = parkBase[i]
Awaiting(i) == phase[i] = "decision" /\ parkBase[i] = main /\ ~hold[i] /\ ~Decided(i)
Stale(i) == phase[i] = "decision" /\ parkBase[i] # main /\ ~hold[i] /\ ~Decided(i)

Begin(i) ==
  /\ phase[i] = "queued"
  /\ (Bound => lane = 0)
  /\ phase' = [phase EXCEPT ![i] = "checking"]
  /\ lane' = i
  /\ requeued' = [requeued EXCEPT ![i] = FALSE]
  /\ UNCHANGED <<base, main, parkBase, approved, hold>>

\* Without a choice for the integration on the current base the report parks on that base.
Park(i) ==
  /\ phase[i] = "checking"
  /\ lane = i
  /\ ~Approved(i)
  /\ phase' = [phase EXCEPT ![i] = "decision"]
  /\ parkBase' = [parkBase EXCEPT ![i] = main]
  /\ lane' = IF Yield THEN 0 ELSE i
  /\ UNCHANGED <<base, main, approved, hold, requeued>>

\* Main or the commander chooses to install the parked integration.
Decide(i) ==
  /\ phase[i] = "decision"
  /\ ~hold[i]
  /\ approved' = [approved EXCEPT ![i] = parkBase[i]]
  /\ UNCHANGED <<phase, lane, base, main, parkBase, hold, requeued>>

Resume(i) ==
  /\ phase[i] = "decision"
  /\ lane = 0
  /\ Decided(i)
  /\ phase' = [phase EXCEPT ![i] = "checking"]
  /\ lane' = i
  \* A report returning on its own answer is not a bounded re-entry: a choice that arrives after
  \* main moved costs its own new integration, as it did before.
  /\ requeued' = [requeued EXCEPT ![i] = FALSE]
  /\ UNCHANGED <<base, main, parkBase, approved, hold>>

Requeue(i) ==
  /\ Rebase
  /\ Stale(i)
  /\ lane = 0
  /\ (Limit => \A j \in Reports : ~Awaiting(j))
  /\ phase' = [phase EXCEPT ![i] = "checking"]
  /\ lane' = i
  /\ requeued' = [requeued EXCEPT ![i] = TRUE]
  /\ UNCHANGED <<base, main, parkBase, approved, hold>>

Check(i) ==
  /\ phase[i] = "checking"
  /\ lane = i
  /\ Approved(i)
  /\ phase' = [phase EXCEPT ![i] = "ready"]
  /\ base' = [base EXCEPT ![i] = main]
  /\ UNCHANGED <<lane, main, parkBase, approved, hold, requeued>>

Fail(i) ==
  /\ phase[i] \in {"checking", "ready"}
  /\ lane = i
  /\ phase' = [phase EXCEPT ![i] = IF Invalidate \/ @ = "checking" THEN "queued" ELSE @]
  /\ lane' = 0
  /\ UNCHANGED <<base, main, parkBase, approved, hold, requeued>>

Merge(i) ==
  /\ phase[i] = "ready"
  /\ lane = i
  /\ base[i] = main
  /\ phase' = [phase EXCEPT ![i] = "done"]
  /\ main' = i
  /\ lane' = 0
  /\ UNCHANGED <<base, parkBase, approved, hold, requeued>>

Next == \E i \in Reports : Begin(i) \/ Park(i) \/ Decide(i) \/ Resume(i) \/
  Requeue(i) \/ Check(i) \/ Fail(i) \/ Merge(i)
Spec == Init /\ [][Next]_vars
OnePublication == \A i \in Reports : phase[i] \in {"checking", "ready"} => lane = i
ParkedNotHolding == \A i \in Reports : phase[i] = "decision" => lane # i
\* A report reaches the merge turn only with a choice made for an integration on its own base.
NoStaleApproval == \A i \in Reports : phase[i] = "ready" => approved[i] = base[i]
\* With the lane free and nobody awaiting a choice on the current base, a stale wait can end.
\* This restates Requeue's guard: it pins the guard, and the serial_queue fixture shows the end.
StaleHasExit == \A i \in Reports :
  (Stale(i) /\ lane = 0 /\ \A j \in Reports : ~Awaiting(j)) => ENABLED Requeue(i)
\* Re-entry for main's missing choice leaves at most one integration awaiting a choice per base.
OneRequeuedAwaiting == Cardinality({i \in Reports : Awaiting(i) /\ requeued[i]}) <= 1
====
