---- MODULE PeerHost ----
EXTENDS FiniteSets, Naturals
\* One peer host with Slots work slots, its rows in the controller's ledger and two
\* ready tasks. The controller answers discovery and nomination by `peerReserve` in Rotation.lean
\* over all of the host's open rows: only discovery replays a reserved row, is busy while a row
\* occupies the host (`peerOccupies`), and otherwise writes a fresh reservation while
\* the peer reports a free slot. The peer opens a window for a reply, the controller
\* registers it, its worker reports, and the pane may go away at any time; finish
\* closes the row once its windows are gone. A reported worker may keep its window
\* forever, as an OpenCode pane whose input state cannot be read does.
\* Replies can be lost; asking again replays a reserved row.
\* The model over-approximates the code: a window frees its slot when it goes, while the
\* code holds the slot until finish, and the guard is on a window, while the code refuses
\* any reply naming a slot it holds. Its safety results therefore hold for the code.
\* Guarded: a reply naming a reservation whose window the peer holds opens none.
\* Occupancy: a registered worker occupies the host until it reported.
CONSTANTS Guarded, Occupancy, Slots, ReplayOnClaim
Tasks == {"t1", "t2"}
VARIABLES row, reported, windows, told, pending, wrong
vars == <<row, reported, windows, told, pending, wrong>>

Init == /\ row = [t \in Tasks |-> "none"] /\ reported = [t \in Tasks |-> FALSE]
        /\ windows = [t \in Tasks |-> 0] /\ told = {} /\ pending = {} /\ wrong = FALSE

Used == windows["t1"] + windows["t2"]
Occupies(t) == row[t] = "reserved" \/ (Occupancy /\ row[t] = "registered" /\ ~reported[t])
Working(t) == row[t] = "reserved" \/ (row[t] = "registered" /\ ~reported[t])

\* Separate snapshots can nominate different tasks on the same host.
Discover(t) == /\ row[t] = "none" /\ t \notin pending
               /\ \A u \in Tasks : ~Occupies(u)
               /\ pending' = pending \cup {t}
               /\ UNCHANGED <<row, reported, windows, told, wrong>>
\* Only discovery can replay. A late nomination cannot return the winner's task.
Stale(t) == /\ t \in pending /\ \E u \in Tasks : Occupies(u)
            /\ pending' = pending \ {t}
            /\ wrong' = (\E u \in Tasks : row[u] = "reserved" /\ u # t /\ ReplayOnClaim)
            /\ UNCHANGED <<row, reported, windows, told>>
Reserve(t) == /\ row[t] = "none" /\ t \in pending
              /\ pending' = pending \ {t}
              /\ \A u \in Tasks : ~Occupies(u)
              /\ Used < Slots
              /\ row' = [row EXCEPT ![t] = "reserved"]
              /\ UNCHANGED <<reported, windows, told, wrong>>
\* The reply, sent again for every later `discover` while the row is reserved.
Reply(t) == /\ row[t] = "reserved" /\ t \notin told
            /\ told' = told \cup {t}
            /\ UNCHANGED <<row, reported, windows, pending, wrong>>
\* The peer claims a slot and opens a window for the reply it received.
Open(t) == /\ t \in told /\ Used < Slots
           /\ (Guarded => windows[t] = 0)
           /\ windows' = [windows EXCEPT ![t] = @ + 1]
           /\ told' = told \ {t}
           /\ UNCHANGED <<row, reported, pending, wrong>>
Register(t) == /\ row[t] = "reserved" /\ windows[t] > 0
               /\ row' = [row EXCEPT ![t] = "registered"]
               /\ UNCHANGED <<reported, windows, told, pending, wrong>>
Report(t) == /\ row[t] = "registered" /\ windows[t] > 0 /\ ~reported[t]
             /\ reported' = [reported EXCEPT ![t] = TRUE]
             /\ UNCHANGED <<row, windows, told, pending, wrong>>
Gone(t) == /\ windows[t] > 0
           /\ windows' = [windows EXCEPT ![t] = @ - 1]
           /\ UNCHANGED <<row, reported, told, pending, wrong>>
Finish(t) == /\ row[t] \in {"reserved", "registered"} /\ windows[t] = 0
             /\ row' = [row EXCEPT ![t] = "finished"]
             /\ told' = told \ {t}
             /\ UNCHANGED <<reported, windows, pending, wrong>>

Next == \E t \in Tasks : Discover(t) \/ Stale(t) \/ Reserve(t) \/ Reply(t) \/ Open(t) \/ Register(t)
                         \/ Report(t) \/ Gone(t) \/ Finish(t)

ExactChoice == ~wrong
OneWindow == \A t \in Tasks : windows[t] <= 1
OneWorking == Cardinality({t \in Tasks : Working(t)}) <= 1
WithinSlots == Used <= Slots
\* Not an invariant: PeerHost-Progress requires TLC to violate it, which shows that a
\* second task registers while the first, reported, keeps its window.
Blocked == ~(reported["t1"] /\ windows["t1"] > 0 /\ row["t2"] = "registered")
Spec == Init /\ [][Next]_vars
====
