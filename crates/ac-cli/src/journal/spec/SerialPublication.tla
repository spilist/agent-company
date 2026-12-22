---- MODULE SerialPublication ----
\* A small number of publication lanes feeds the single installation lane. A report holds a lane
\* from its integration through merge, and every integration is built on the main it was claimed
\* on. A merge strands the others: they give their lanes back and integrate again on the new main.
\* A report parked on a decision gives its lane back so later reports keep progressing. A decision
\* applies to the integration on the base it was parked on: when main moves past that base, an
\* unheld parked report re-enters a lane for a new integration, and at most one re-entered report
\* awaits a choice on the current base.
\* Bound=FALSE models unlimited publications; Yield=FALSE a parked report that keeps its lane;
\* Invalidate=FALSE a failed final check that stays ready; Rebase=FALSE a parked report that waits
\* for its stale base forever; Fresh=FALSE an approval reused on another base; Limit=FALSE every
\* stale report re-entering on the same base; Mark=FALSE a second re-entry while the first is still
\* being checked in another lane; Guard=FALSE a merge of an integration main has moved past.
EXTENDS Integers, FiniteSets
CONSTANT Bound, Yield, Invalidate, Rebase, Fresh, Limit, Mark, Guard
Reports == 1..4
Capacity == 2
\* hold marks a report with a commander hold, an unanswered question or a recorded refusal. It is
\* fixed per behavior: a lifted hold may legitimately let a second re-entered report await.
\* onto is the main a merged report landed on.
VARIABLES phase, lanes, base, main, approved, hold, requeued, onto
vars == <<phase, lanes, base, main, approved, hold, requeued, onto>>

Init == /\ phase = [i \in Reports |-> "queued"]
        /\ lanes = {}
        /\ base = [i \in Reports |-> 0]
        /\ main = 0
        /\ approved = [i \in Reports |-> -1]
        /\ hold \in [Reports -> BOOLEAN]
        /\ requeued = [i \in Reports |-> FALSE]
        /\ onto = [i \in Reports |-> 0]

\* Integer approvals: -1 is none, otherwise the base whose integration was approved.
Approved(i) == IF Fresh THEN approved[i] = base[i] ELSE approved[i] >= 0
Decided(i) == approved[i] = base[i]
Awaiting(i) == phase[i] = "decision" /\ base[i] = main /\ ~hold[i] /\ ~Decided(i)
Stale(i) == phase[i] = "decision" /\ base[i] # main /\ ~hold[i] /\ ~Decided(i)
Room == Cardinality(lanes) < Capacity
Reentering == \E j \in lanes : requeued[j]

Claim(i, again) ==
  /\ phase' = [phase EXCEPT ![i] = "checking"]
  /\ lanes' = lanes \cup {i}
  /\ base' = [base EXCEPT ![i] = main]
  /\ requeued' = [requeued EXCEPT ![i] = again]
  /\ UNCHANGED <<main, approved, hold, onto>>

Begin(i) == phase[i] = "queued" /\ (Bound => Room) /\ Claim(i, FALSE)

\* Without a choice for the integration on the current base the report parks on that base.
Park(i) ==
  /\ phase[i] = "checking"
  /\ i \in lanes
  /\ base[i] = main
  /\ ~Approved(i)
  /\ phase' = [phase EXCEPT ![i] = "decision"]
  /\ lanes' = IF Yield THEN lanes \ {i} ELSE lanes
  /\ UNCHANGED <<base, main, approved, hold, requeued, onto>>

\* Main or the commander chooses to install the parked integration.
Decide(i) ==
  /\ phase[i] = "decision"
  /\ ~hold[i]
  /\ approved' = [approved EXCEPT ![i] = base[i]]
  /\ UNCHANGED <<phase, lanes, base, main, hold, requeued, onto>>

\* A report returning on its own answer is not a bounded re-entry: a choice that arrives after
\* main moved costs its own new integration, as it did before.
Resume(i) == phase[i] = "decision" /\ Decided(i) /\ Room /\ Claim(i, FALSE)

Requeue(i) ==
  /\ Rebase
  /\ Stale(i)
  /\ Room
  /\ (Limit => \A j \in Reports : ~Awaiting(j))
  /\ (Mark => ~Reentering)
  /\ Claim(i, TRUE)

Check(i) ==
  /\ phase[i] = "checking"
  /\ i \in lanes
  /\ Approved(i)
  /\ phase' = [phase EXCEPT ![i] = "ready"]
  /\ UNCHANGED <<lanes, base, main, approved, hold, requeued, onto>>

\* A blocker, a failed run or a main that moved past the integration gives the lane back.
Fail(i) ==
  /\ phase[i] \in {"checking", "ready"}
  /\ i \in lanes
  /\ phase' = [phase EXCEPT ![i] = IF Invalidate \/ @ = "checking" THEN "queued" ELSE @]
  /\ lanes' = lanes \ {i}
  /\ UNCHANGED <<base, main, approved, hold, requeued, onto>>

Merge(i) ==
  /\ phase[i] = "ready"
  /\ i \in lanes
  /\ (Guard => base[i] = main)
  /\ phase' = [j \in Reports |-> IF j = i THEN "done"
                ELSE IF phase[j] = "ready" /\ Invalidate THEN "checking" ELSE phase[j]]
  /\ onto' = [onto EXCEPT ![i] = main]
  /\ main' = i
  /\ lanes' = lanes \ {i}
  /\ UNCHANGED <<base, approved, hold, requeued>>

Next == \E i \in Reports : Begin(i) \/ Park(i) \/ Decide(i) \/ Resume(i) \/
  Requeue(i) \/ Check(i) \/ Fail(i) \/ Merge(i)
Spec == Init /\ [][Next]_vars
BoundedPublication == /\ Cardinality(lanes) <= Capacity
                      /\ \A i \in Reports : phase[i] \in {"checking", "ready"} => i \in lanes
ParkedNotHolding == \A i \in Reports : phase[i] = "decision" => i \notin lanes
\* What reaches main is the integration that was checked on that very main.
MergedOnMain == \A i \in Reports : phase[i] = "done" => base[i] = onto[i]
\* A report reaches the merge turn only with a choice made for an integration on its own base.
NoStaleApproval == \A i \in Reports : phase[i] = "ready" => approved[i] = base[i]
\* With a lane free and no re-entry outstanding, a stale wait can end.
\* This restates Requeue's guard: it pins the guard, and the serial_queue fixture shows the end.
StaleHasExit == \A i \in Reports :
  (Stale(i) /\ Room /\ ~Reentering /\ \A j \in Reports : ~Awaiting(j)) => ENABLED Requeue(i)
\* Re-entry for main's missing choice leaves at most one integration awaiting a choice per base.
OneRequeuedAwaiting == Cardinality({i \in Reports : Awaiting(i) /\ requeued[i]}) <= 1
====
