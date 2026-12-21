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
\* Revoke: dropping it also revokes the holder's registration, so its windows can no longer
\* register and a runner it already has stops counting as one (its key and grant are gone).
\* Locked: one tick at a time per starter, and a reply naming a reservation whose
\* window the starter already holds opens none, so a replayed reply opens one window
\* (the name check in peer.rs; PeerHost.tla checks it beside the host's other work).
CONSTANTS Fenced, Owned, Expire, Locked, Revoke
Peers == {"a", "b"}
Starters == Peers \cup {"here"}
None == "none"
VARIABLES held, told, windows, runners, offline, seen, revoked
vars == <<held, told, windows, runners, offline, seen, revoked>>

Init == /\ held = None /\ told = {} /\ offline = {} /\ seen = {} /\ revoked = {}
        /\ windows = [s \in Starters |-> 0] /\ runners = [s \in Starters |-> 0]

Up(s) == s \notin offline
\* A peer may pause indefinitely after reading. Other starters still see the same task.
Discover(s) == /\ Up(s) /\ held = None /\ s \notin seen
               /\ seen' = seen \cup {s}
               /\ UNCHANGED <<held, told, windows, runners, offline, revoked>>
\* Writing the reservation and sending the reply are separate steps.
Reserve(s) == /\ Up(s) /\ s \in seen /\ windows[s] = 0 /\ held # s
              /\ (Fenced => held = None)
              /\ held' = s /\ seen' = seen \ {s}
              /\ told' = told \ {s} /\ revoked' = revoked \ {s}
              /\ UNCHANGED <<windows, runners, offline>>
\* The same request replays the reservation the controller already wrote.
Reply(s) == /\ Up(s) /\ held = s /\ s \notin told
            /\ told' = told \cup {s}
            /\ UNCHANGED <<held, windows, runners, offline, seen, revoked>>
\* A reply opens a window without asking the controller again.
Open(s) == /\ s \in told /\ windows[s] < 2
           /\ (Locked => windows[s] = 0)
           /\ windows' = [windows EXCEPT ![s] = @ + 1]
           /\ UNCHANGED <<held, told, runners, offline, seen, revoked>>
\* Registration is checked against the ledger; every window of the holder can ask.
Register(s) == /\ Up(s) /\ held = s /\ s \notin revoked /\ runners[s] < windows[s]
               /\ runners' = [runners EXCEPT ![s] = @ + 1]
               /\ UNCHANGED <<held, told, windows, offline, seen, revoked>>
\* A refused window holds no key and is closed.
Refused(s) == /\ Up(s) /\ held # s /\ runners[s] < windows[s]
              /\ windows' = [windows EXCEPT ![s] = @ - 1] /\ told' = told \ {s}
              /\ UNCHANGED <<held, runners, offline, seen, revoked>>
Exit(s) == /\ runners[s] > 0
           /\ runners' = [runners EXCEPT ![s] = @ - 1]
           /\ windows' = [windows EXCEPT ![s] = @ - 1]
           /\ UNCHANGED <<held, told, offline, seen, revoked>>
\* A finish needs every window of the finishing starter gone.
Finish(s) == /\ Up(s) /\ windows[s] = 0 /\ held # None
             /\ (Owned => held = s)
             /\ held' = None /\ told' = told \ {s}
             /\ UNCHANGED <<windows, runners, offline, seen, revoked>>
\* Main releases only after confirming the holder's windows are gone.
MainRelease == /\ held # None /\ windows[held] = 0
               /\ held' = None /\ told' = told \ {held}
               /\ UNCHANGED <<windows, runners, offline, seen, revoked>>
Drop == /\ Expire /\ held \in offline
        /\ held' = None
        /\ revoked' = IF Revoke THEN revoked \cup {held} ELSE revoked
        /\ UNCHANGED <<told, windows, runners, offline, seen>>
Network == /\ offline' \in SUBSET Peers
           /\ UNCHANGED <<held, told, windows, runners, seen, revoked>>

Next == Network \/ Drop \/ MainRelease \/
        \E s \in Starters : Discover(s) \/ Reserve(s) \/ Reply(s) \/ Open(s) \/ Register(s)
                            \/ Refused(s) \/ Exit(s) \/ Finish(s)

\* A revoked runner holds no key or grant, so it cannot take or report.
Working(s) == IF s \in revoked THEN 0 ELSE runners[s]
OneRunner == Working("a") + Working("b") + Working("here") <= 1
RunnerHolds == \A s \in Starters : Working(s) > 0 => held = s
Spec == Init /\ [][Next]_vars
====
