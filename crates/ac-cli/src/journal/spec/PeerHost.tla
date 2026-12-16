---- MODULE PeerHost ----
EXTENDS FiniteSets, Naturals
\* One peer host with Slots work slots, its rows in the controller's ledger and two
\* ready tasks. The controller answers discovery and nomination by `peerReserve` in Rotation.lean
\* over all of the host's open rows: only discovery replays a reserved row, is busy while a row
\* occupies the host (`peerOccupies`), and otherwise writes a fresh reservation while
\* the peer reports a free slot. The peer opens a window for a reply, the controller
\* registers it, which routes the task's conversation to the worker and grants it work, and
\* the pane may go away at any time; the CLI may also keep its window forever, as an OpenCode
\* pane whose input state cannot be read does, so `Gone` has no fairness.
\* The journal is abstracted to the task's phase: `cancel` and `revise` are main's and move it
\* while the worker's route and grant stay; `reported` is the fact `retire::reported` reads, any
\* report of the worker on the task, which no revision clears.
\* Registration precedes a Take. A fresh Take is checked inside the journal
\* transaction. Replaying a durable receipt or losing a reply stutters. Revoke
\* and Unroute can commit separately. Reserve serializes with journal writers
\* through its ledger insert. Extra authority can appear even after revocation.
\* Gone abstracts actual clean exit, not a missed listing (see Worker.lean).
CONSTANTS Guarded, Occupancy, Slots, ReplayOnClaim, Fence
Tasks == {"t1", "t2"}
VARIABLES row, reported, windows, slot, told, pending, wrong, phase, routed, grant
vars == <<row, reported, windows, slot, told, pending, wrong, phase, routed, grant>>
peer == <<row, windows, slot, told, pending, wrong>>
work == <<reported, phase, routed, grant>>

Init == /\ row = [t \in Tasks |-> "none"] /\ reported = [t \in Tasks |-> FALSE]
        /\ windows = [t \in Tasks |-> 0] /\ slot = [t \in Tasks |-> FALSE]
        /\ told = {} /\ pending = {} /\ wrong = FALSE
        /\ phase = [t \in Tasks |-> "ready"] /\ routed = [t \in Tasks |-> FALSE]
        /\ grant = [t \in Tasks |-> "none"]

Used == Cardinality({t \in Tasks : slot[t]})
\* The store shows the recall; a request alone is not shown.
Recalled(t) == ~routed[t] /\ grant[t] = "revoked"
Active(t) == phase[t] = "running"
Retired(t) == (reported[t] \/ Recalled(t)) /\ ~(Fence /\ Active(t))
Busy(t) == Occupancy /\ row[t] = "registered" /\ ~Retired(t)
Occupies(t) == row[t] = "reserved" \/ Busy(t)
\* Count actual claims, reservations and workers still able to take.
Working(t) == row[t] = "reserved" \/ (row[t] = "registered" /\ (Active(t) \/
               (phase[t] = "ready" /\ routed[t] /\ grant[t] = "live" /\ ~reported[t])))

\* Separate snapshots can nominate different tasks on the same host.
Discover(t) == /\ row[t] = "none" /\ t \notin pending /\ phase[t] = "ready"
               /\ \A u \in Tasks : ~Occupies(u)
               /\ pending' = pending \cup {t}
               /\ UNCHANGED <<row, windows, slot, told, wrong>> /\ UNCHANGED work
\* Only discovery can replay. A late nomination cannot return the winner's task.
Stale(t) == /\ t \in pending /\ \E u \in Tasks : Occupies(u)
            /\ pending' = pending \ {t}
            /\ wrong' = (\E u \in Tasks : row[u] = "reserved" /\ u # t /\ ReplayOnClaim)
            /\ UNCHANGED <<row, windows, slot, told>> /\ UNCHANGED work
Reserve(t) == /\ row[t] = "none" /\ t \in pending /\ phase[t] = "ready"
              /\ pending' = pending \ {t}
              /\ \A u \in Tasks : ~Occupies(u)
              /\ Used < Slots
              /\ row' = [row EXCEPT ![t] = "reserved"]
              /\ UNCHANGED <<windows, slot, told, wrong>> /\ UNCHANGED work
\* The reply, sent again for every later `discover` while the row is reserved.
Reply(t) == /\ row[t] = "reserved" /\ t \notin told
            /\ \A u \in Tasks : ~Busy(u)
            /\ told' = told \cup {t}
            /\ UNCHANGED <<row, windows, slot, pending, wrong>> /\ UNCHANGED work
\* The peer claims a slot and opens a window for the reply it received.
Open(t) == /\ t \in told /\ Used < Slots
           /\ (Guarded => ~slot[t])
           /\ windows' = [windows EXCEPT ![t] = @ + 1]
           /\ slot' = [slot EXCEPT ![t] = TRUE]
           /\ told' = told \ {t}
           /\ UNCHANGED <<row, pending, wrong>> /\ UNCHANGED work
Register(t) == /\ \A u \in Tasks : ~Busy(u)
               /\ row[t] = "reserved" /\ windows[t] > 0
               /\ row' = [row EXCEPT ![t] = "registered"]
               /\ routed' = [routed EXCEPT ![t] = TRUE]
               /\ grant' = [grant EXCEPT ![t] = "live"]
               /\ UNCHANGED <<windows, slot, told, pending, wrong, reported, phase>>
\* `take` needs the session, a work grant and the route; the journal needs a ready task.
Take(t) == /\ row[t] = "registered" /\ windows[t] > 0 /\ routed[t]
           /\ phase[t] = "ready" /\ grant[t] \in {"live", "extra"}
           /\ Fence => (~reported[t] /\ grant[t] = "live")
           /\ phase' = [phase EXCEPT ![t] = "running"]
           /\ UNCHANGED peer /\ UNCHANGED <<reported, routed, grant>>
Report(t) == /\ row[t] = "registered" /\ windows[t] > 0 /\ routed[t] /\ grant[t] # "revoked"
             /\ phase[t] = "running"
             /\ phase' = [phase EXCEPT ![t] = "reported"]
             /\ reported' = [reported EXCEPT ![t] = TRUE]
             /\ UNCHANGED peer /\ UNCHANGED <<routed, grant>>
\* Main cancels or revises the task; neither touches the worker's route or grant.
Cancel(t) == /\ phase[t] \in {"ready", "running", "reported"} /\ row[t] # "none"
             /\ phase' = [phase EXCEPT ![t] = "cancelled"]
             /\ UNCHANGED peer /\ UNCHANGED <<reported, routed, grant>>
Revise(t) == /\ phase[t] \in {"running", "reported", "cancelled"} /\ row[t] # "none"
             /\ phase' = [phase EXCEPT ![t] = "ready"]
             /\ UNCHANGED peer /\ UNCHANGED <<reported, routed, grant>>
Revoke(t) == /\ row[t] = "registered" /\ phase[t] = "cancelled" /\ ~reported[t]
             /\ grant[t] = "live"
             /\ grant' = [grant EXCEPT ![t] = "revoked"]
             /\ UNCHANGED peer /\ UNCHANGED <<reported, phase, routed>>
Unroute(t) == /\ row[t] = "registered" /\ grant[t] = "revoked" /\ routed[t]
              /\ phase[t] = "cancelled"
              /\ routed' = [routed EXCEPT ![t] = FALSE]
              /\ UNCHANGED peer /\ UNCHANGED <<reported, phase, grant>>
Regrant(t) == /\ row[t] = "registered" /\ grant[t] = "revoked"
              /\ grant' = [grant EXCEPT ![t] = "extra"]
              /\ routed' = [routed EXCEPT ![t] = TRUE]
              /\ UNCHANGED peer /\ UNCHANGED <<reported, phase>>
Gone(t) == /\ windows[t] > 0
           /\ windows' = [windows EXCEPT ![t] = @ - 1]
           /\ UNCHANGED <<row, slot, told, pending, wrong>> /\ UNCHANGED work
Finish(t) == /\ row[t] \in {"reserved", "registered"} /\ windows[t] = 0
             /\ row' = [row EXCEPT ![t] = "finished"]
             /\ slot' = [slot EXCEPT ![t] = FALSE]
             /\ told' = told \ {t}
             /\ UNCHANGED <<windows, pending, wrong>> /\ UNCHANGED work

Next == \E t \in Tasks : Discover(t) \/ Stale(t) \/ Reserve(t) \/ Reply(t) \/ Open(t) \/ Register(t)
                         \/ Take(t) \/ Report(t) \/ Cancel(t) \/ Revise(t)
                         \/ Unroute(t) \/ Revoke(t) \/ Regrant(t) \/ Gone(t) \/ Finish(t)

\* Revoke and return can straddle Revise. Only a still-cancelled task
\* may lose its route through automatic recall, even when Take is fenced.
RecallOnlyCancelled == [][\A t \in Tasks : (routed[t] /\ ~routed'[t]) =>
                                              phase[t] = "cancelled"]_vars
ExactChoice == ~wrong
OneWindow == \A t \in Tasks : windows[t] <= 1
OneWorking == Cardinality({t \in Tasks : Working(t)}) <= 1
NoRetake == \A t \in Tasks : (reported[t] \/ grant[t] = "extra") => ~Active(t)
WithinSlots == Used <= Slots
\* Not invariants: a configuration requires TLC to violate them to show that a second task
\* registers while the first keeps its window, reported or cancelled and unreported.
Blocked == ~(reported["t1"] /\ windows["t1"] > 0 /\ row["t2"] = "registered")
CancelBlocks == ~(phase["t1"] = "cancelled" /\ row["t1"] = "registered" /\ ~reported["t1"]
                  /\ windows["t1"] > 0 /\ row["t2"] = "registered" /\ ~reported["t2"])
Spec == Init /\ [][Next]_vars
\* Upgrade with an outstanding B reply and an old, active retake of A.
Legacy == /\ row = [t \in Tasks |-> IF t = "t1" THEN "registered" ELSE "reserved"]
          /\ reported = [t \in Tasks |-> t = "t1"] /\ slot = reported /\ routed = reported
          /\ windows = [t \in Tasks |-> IF t = "t1" THEN 1 ELSE 0]
          /\ phase = [t \in Tasks |-> IF t = "t1" THEN "running" ELSE "ready"]
          /\ grant = [t \in Tasks |-> IF t = "t1" THEN "live" ELSE "none"]
          /\ told = {} /\ pending = {} /\ wrong = FALSE
Upgrade == Legacy /\ [][Next]_vars
SafeReplay == (row["t1"] = "registered" /\ Active("t1")) => "t2" \notin told
====
