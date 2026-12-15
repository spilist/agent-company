---- MODULE PeerStart ----
EXTENDS FiniteSets, Naturals
\* One ready task. Two peers and the controller's own starters (seat loop,
\* resume, hand start, acting as one) may each reserve it under the controller
\* seat lock, open windows, register one and later finish.
\* A window without a registration holds no key and does no work; a runner is
\* a registered window. Replies can be lost; asking again replays them.
\* Fenced: a reservation excludes the task from every later reserve.
\* Owned: only the reserving starter can finish its reservation.
\* Expire: the controller may drop a reservation when a peer goes silent.
\* Locked: one tick at a time per starter, and a reply naming a reservation whose
\* window the starter already holds opens none, so a replayed reply opens one window
\* (the name check in peer.rs; PeerHost.tla checks it beside the host's other work).
CONSTANTS Fenced, Owned, Expire, Locked
Peers == {"a", "b"}
Starters == Peers \cup {"here"}
None == "none"
VARIABLES held, told, windows, runners, offline, seen
vars == <<held, told, windows, runners, offline, seen>>

Init == /\ held = None /\ told = {} /\ offline = {} /\ seen = {}
        /\ windows = [s \in Starters |-> 0] /\ runners = [s \in Starters |-> 0]

Up(s) == s \notin offline
\* A peer may pause indefinitely after reading. Other starters still see the same task.
Discover(s) == /\ Up(s) /\ held = None /\ s \notin seen
               /\ seen' = seen \cup {s}
               /\ UNCHANGED <<held, told, windows, runners, offline>>
\* Writing the reservation and sending the reply are separate steps.
Reserve(s) == /\ Up(s) /\ s \in seen /\ windows[s] = 0 /\ held # s
              /\ (Fenced => held = None)
              /\ held' = s /\ seen' = seen \ {s}
              /\ told' = told \ {s}
              /\ UNCHANGED <<windows, runners, offline>>
\* The same request replays the reservation the controller already wrote.
Reply(s) == /\ Up(s) /\ held = s /\ s \notin told
            /\ told' = told \cup {s}
            /\ UNCHANGED <<held, windows, runners, offline, seen>>
\* A reply opens a window without asking the controller again.
Open(s) == /\ s \in told /\ windows[s] < 2
           /\ (Locked => windows[s] = 0)
           /\ windows' = [windows EXCEPT ![s] = @ + 1]
           /\ UNCHANGED <<held, told, runners, offline, seen>>
\* Registration is checked against the ledger; every window of the holder can ask.
Register(s) == /\ Up(s) /\ held = s /\ runners[s] < windows[s]
               /\ runners' = [runners EXCEPT ![s] = @ + 1]
               /\ UNCHANGED <<held, told, windows, offline, seen>>
\* A refused window holds no key and is closed.
Refused(s) == /\ Up(s) /\ held # s /\ runners[s] < windows[s]
              /\ windows' = [windows EXCEPT ![s] = @ - 1] /\ told' = told \ {s}
              /\ UNCHANGED <<held, runners, offline, seen>>
Exit(s) == /\ runners[s] > 0
           /\ runners' = [runners EXCEPT ![s] = @ - 1]
           /\ windows' = [windows EXCEPT ![s] = @ - 1]
           /\ UNCHANGED <<held, told, offline, seen>>
\* A finish needs every window of the finishing starter gone.
Finish(s) == /\ Up(s) /\ windows[s] = 0 /\ held # None
             /\ (Owned => held = s)
             /\ held' = None /\ told' = told \ {s}
             /\ UNCHANGED <<windows, runners, offline, seen>>
\* Main releases only after confirming the holder's windows are gone.
MainRelease == /\ held # None /\ windows[held] = 0
               /\ held' = None /\ told' = told \ {held}
               /\ UNCHANGED <<windows, runners, offline, seen>>
Drop == /\ Expire /\ held \in offline
        /\ held' = None
        /\ UNCHANGED <<told, windows, runners, offline, seen>>
Network == /\ offline' \in SUBSET Peers
           /\ UNCHANGED <<held, told, windows, runners, seen>>

Next == Network \/ Drop \/ MainRelease \/
        \E s \in Starters : Discover(s) \/ Reserve(s) \/ Reply(s) \/ Open(s) \/ Register(s)
                            \/ Refused(s) \/ Exit(s) \/ Finish(s)

OneRunner == runners["a"] + runners["b"] + runners["here"] <= 1
RunnerHolds == \A s \in Starters : runners[s] > 0 => held = s
Spec == Init /\ [][Next]_vars
====
