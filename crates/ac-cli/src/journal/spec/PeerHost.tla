---- MODULE PeerHost ----
EXTENDS FiniteSets, Naturals
\* One peer host's controller rows and peer-local slots: Observe snapshots free and held
\* atomically. A fresh reservation needs a fresh observation, a reported free seat, and
\* U < free where U counts open rows absent from held. Unheld reserved rows replay when
\* no fresh seat remains; local claim, window, early-release and orphan release failures
\* are distinguished. Controller finish keeps the local slot until ReleaseLocal.
CONSTANTS Guarded, ReplayOnClaim, Fence, Capacity, Bounded, Slots
Tasks == {"t1", "t2"}
VARIABLES row, reported, windows, slot, held, other, free, fresh, told, pending, wrong, phase, routed, grant, stale
vars == <<row, reported, windows, slot, held, other, free, fresh, told, pending, wrong, phase, routed, grant, stale>>
peer == <<row, windows, slot, held, told, pending>>
work == <<reported, phase, routed, grant>>

Init == /\ row = [t \in Tasks |-> "none"] /\ reported = [t \in Tasks |-> FALSE]
        /\ windows = [t \in Tasks |-> 0] /\ slot = [t \in Tasks |-> FALSE]
        /\ held = [t \in Tasks |-> FALSE] /\ other = 0 /\ free = 0 /\ fresh = FALSE
        /\ told = {} /\ pending = {} /\ wrong = FALSE
        /\ phase = [t \in Tasks |-> "ready"] /\ routed = [t \in Tasks |-> FALSE]
        /\ grant = [t \in Tasks |-> "none"] /\ stale = [t \in Tasks |-> FALSE]

Used == other + Cardinality({t \in Tasks : slot[t]})
OpenRow(t) == row[t] \in {"reserved", "registered"}
Unheld(t) == OpenRow(t) /\ ~held[t]
U == Cardinality({t \in Tasks : Unheld(t)})
Room == ~Capacity \/ free > 0
Bound == ~Bounded \/ U < free
Active(t) == phase[t] = "running"
Recalled(t) == ~routed[t] /\ grant[t] = "revoked"

Observe == /\ free' = Slots - Used
           /\ held' = slot
           /\ fresh' = TRUE
           /\ UNCHANGED <<row, reported, windows, slot, other, told, pending, wrong, phase, routed, grant, stale>>
OtherClaim == /\ Used < Slots
             /\ other' = other + 1
             /\ UNCHANGED peer /\ UNCHANGED <<reported, free, fresh, wrong, phase, routed, grant, stale>>
Discover(t) == /\ row[t] = "none" /\ t \notin pending /\ phase[t] = "ready"
              /\ fresh /\ Room /\ Bound
              /\ pending' = pending \cup {t}
              /\ fresh' = FALSE
              /\ UNCHANGED <<row, reported, windows, slot, held, other, free, told, wrong, phase, routed, grant, stale>>
Stale(t) == /\ t \in pending
           /\ ((row[t] # "none") \/ (Bounded /\ ~(U < free)))
           /\ pending' = pending \ {t}
           /\ fresh' = FALSE
           /\ wrong' = (wrong \/ (\E u \in Tasks : Unheld(u) /\ u # t /\ ReplayOnClaim))
           /\ UNCHANGED <<row, reported, windows, slot, held, other, free, told, phase, routed, grant, stale>>
Reserve(t) == /\ row[t] = "none" /\ t \in pending /\ phase[t] = "ready"
             /\ fresh /\ Room /\ Bound
             /\ row' = [row EXCEPT ![t] = "reserved"]
             /\ pending' = pending \ {t}
             /\ told' = told \cup {t}
             /\ fresh' = FALSE
             /\ stale' = [stale EXCEPT ![t] = FALSE]
             /\ UNCHANGED <<reported, windows, slot, held, other, free, wrong, phase, routed, grant>>
ReserveLost(t) == /\ row[t] = "none" /\ t \in pending /\ phase[t] = "ready"
                 /\ fresh /\ Room /\ Bound
                 /\ row' = [row EXCEPT ![t] = "reserved"]
                 /\ pending' = pending \ {t}
                 /\ fresh' = FALSE
                 /\ stale' = [stale EXCEPT ![t] = FALSE]
                 /\ UNCHANGED <<reported, windows, slot, held, other, free, told, wrong, phase, routed, grant>>
Replay(t) == /\ row[t] = "reserved" /\ t \notin told
            /\ (Guarded => (~held[t] /\ ~slot[t] /\ windows[t] = 0)) /\ fresh /\ Room /\ ~stale[t] /\ phase[t] = "ready"
            /\ told' = told \cup {t}
            /\ fresh' = FALSE
            /\ UNCHANGED <<row, reported, windows, slot, held, other, free, pending, wrong, phase, routed, grant, stale>>
ReplayLost(t) == /\ row[t] = "reserved" /\ t \notin told /\ ~held[t]
               /\ ~slot[t] /\ windows[t] = 0 /\ fresh /\ Room /\ ~stale[t] /\ phase[t] = "ready"
               /\ fresh' = FALSE
               /\ UNCHANGED <<row, reported, windows, slot, held, other, free, told, pending, wrong, phase, routed, grant, stale>>
Open(t) == /\ t \in told /\ (Capacity => Used < Slots) /\ (Guarded => ~slot[t])
           /\ ~stale[t] /\ phase[t] = "ready"
           /\ windows' = [windows EXCEPT ![t] = @ + 1]
           /\ slot' = [slot EXCEPT ![t] = TRUE]
           /\ told' = told \ {t}
           /\ fresh' = FALSE
           /\ UNCHANGED <<row, reported, held, other, free, pending, wrong, phase, routed, grant, stale>>
ClaimFail(t) == /\ t \in told /\ row[t] = "reserved" /\ ~slot[t] /\ windows[t] = 0
               /\ row' = [row EXCEPT ![t] = "finished"]
               /\ told' = told \ {t}
               /\ fresh' = FALSE
               /\ UNCHANGED <<reported, windows, slot, held, other, free, pending, wrong, phase, routed, grant, stale>>
EarlyRelease(t) == /\ t \in told /\ row[t] = "reserved" /\ ~slot[t] /\ windows[t] = 0
                  /\ told' = told \ {t}
                  /\ fresh' = FALSE
                  /\ UNCHANGED <<row, reported, windows, slot, held, other, free, pending, wrong, phase, routed, grant, stale>>
WindowFail(t) == /\ row[t] = "reserved" /\ slot[t] /\ windows[t] > 0
               /\ row' = [row EXCEPT ![t] = "finished"]
               /\ slot' = [slot EXCEPT ![t] = FALSE]
               /\ windows' = [windows EXCEPT ![t] = @ - 1]
               /\ told' = told \ {t}
               /\ fresh' = FALSE
               /\ UNCHANGED <<reported, held, other, free, pending, wrong, phase, routed, grant, stale>>
Register(t) == /\ row[t] = "reserved" /\ windows[t] > 0 /\ ~stale[t] /\ phase[t] = "ready"
              /\ row' = [row EXCEPT ![t] = "registered"]
              /\ fresh' = FALSE
              /\ routed' = [routed EXCEPT ![t] = TRUE]
              /\ grant' = [grant EXCEPT ![t] = "live"]
              /\ UNCHANGED <<reported, windows, slot, held, other, free, told, pending, wrong, phase, stale>>
Take(t) == /\ row[t] = "registered" /\ windows[t] > 0 /\ routed[t]
           /\ phase[t] = "ready" /\ grant[t] \in {"live", "extra"}
           /\ Fence => (~reported[t] /\ grant[t] = "live")
           /\ phase' = [phase EXCEPT ![t] = "running"]
           /\ UNCHANGED peer /\ UNCHANGED <<reported, routed, grant, other, free, fresh, wrong, stale>>
Report(t) == /\ row[t] = "registered" /\ windows[t] > 0 /\ routed[t] /\ grant[t] # "revoked"
             /\ phase[t] = "running"
             /\ phase' = [phase EXCEPT ![t] = "reported"]
             /\ reported' = [reported EXCEPT ![t] = TRUE]
             /\ UNCHANGED peer /\ UNCHANGED <<routed, grant, other, free, fresh, wrong, stale>>
Cancel(t) == /\ phase[t] \in {"ready", "running", "reported"} /\ row[t] # "none"
             /\ phase' = [phase EXCEPT ![t] = "cancelled"]
             /\ stale' = [stale EXCEPT ![t] = TRUE]
             /\ UNCHANGED peer /\ UNCHANGED <<reported, routed, grant, other, free, fresh, wrong>>
Revise(t) == /\ phase[t] \in {"running", "reported", "cancelled"} /\ row[t] # "none"
             /\ phase' = [phase EXCEPT ![t] = "ready"]
             /\ stale' = [stale EXCEPT ![t] = TRUE]
             /\ UNCHANGED peer /\ UNCHANGED <<reported, routed, grant, other, free, fresh, wrong>>
Revoke(t) == /\ row[t] = "registered" /\ phase[t] = "cancelled" /\ ~reported[t]
             /\ grant[t] = "live"
             /\ grant' = [grant EXCEPT ![t] = "revoked"]
             /\ UNCHANGED peer /\ UNCHANGED <<reported, phase, routed, other, free, fresh, wrong, stale>>
Unroute(t) == /\ row[t] = "registered" /\ grant[t] = "revoked" /\ routed[t]
              /\ phase[t] = "cancelled"
              /\ routed' = [routed EXCEPT ![t] = FALSE]
              /\ UNCHANGED peer /\ UNCHANGED <<reported, phase, grant, other, free, fresh, wrong, stale>>
Regrant(t) == /\ row[t] = "registered" /\ grant[t] = "revoked"
              /\ grant' = [grant EXCEPT ![t] = "extra"]
              /\ routed' = [routed EXCEPT ![t] = TRUE]
              /\ UNCHANGED peer /\ UNCHANGED <<reported, phase, other, free, fresh, wrong, stale>>
Gone(t) == /\ windows[t] > 0
           /\ windows' = [windows EXCEPT ![t] = @ - 1]
           /\ UNCHANGED <<row, reported, slot, held, other, free, fresh, told, pending, wrong, phase, routed, grant, stale>>
FinishRow(t) == /\ row[t] \in {"reserved", "registered"} /\ windows[t] = 0
                /\ row' = [row EXCEPT ![t] = "finished"]
                /\ told' = told \ {t}
                /\ fresh' = FALSE
                /\ UNCHANGED <<reported, windows, slot, held, other, free, pending, wrong, phase, routed, grant, stale>>
ReleaseLocal(t) == /\ row[t] = "finished" /\ slot[t] /\ windows[t] = 0
                   /\ slot' = [slot EXCEPT ![t] = FALSE]
                   /\ fresh' = FALSE
                   /\ UNCHANGED <<row, reported, windows, held, other, free, told, pending, wrong, phase, routed, grant, stale>>
OrphanRelease(t) == /\ OpenRow(t) /\ slot[t] /\ windows[t] = 0
                    /\ slot' = [slot EXCEPT ![t] = FALSE]
                    /\ fresh' = FALSE
                    /\ UNCHANGED <<row, reported, windows, held, other, free, told, pending, wrong, phase, routed, grant, stale>>

Next == Observe \/ OtherClaim \/
        \E t \in Tasks : Discover(t) \/ Stale(t) \/ Reserve(t) \/ ReserveLost(t) \/ Replay(t) \/ ReplayLost(t)
                         \/ Open(t) \/ ClaimFail(t) \/ EarlyRelease(t) \/ WindowFail(t) \/ Register(t)
                         \/ Take(t) \/ Report(t) \/ Cancel(t) \/ Revise(t) \/ Unroute(t)
                         \/ Revoke(t) \/ Regrant(t) \/ Gone(t) \/ FinishRow(t)
                         \/ ReleaseLocal(t) \/ OrphanRelease(t)

OneWindow == \A t \in Tasks : windows[t] <= 1
WindowHoldsSlot == \A t \in Tasks : windows[t] > 0 => slot[t]
WithinWindows == Cardinality({t \in Tasks : windows[t] > 0}) <= Slots
WithinSlots == Used <= Slots
OpenWithinSlots == Cardinality({t \in Tasks : OpenRow(t)}) <= Slots
ExactChoice == ~wrong
NoRetake == \A t \in Tasks : (reported[t] \/ grant[t] = "extra") => ~Active(t)
RecallOnlyCancelled == [][\A t \in Tasks : (routed[t] /\ ~routed'[t]) => phase[t] = "cancelled"]_vars
UnregisteredBlocks == ~(row["t1"] = "reserved" /\ slot["t1"] /\ windows["t1"] > 0 /\ row["t2"] = "registered")
CancelBlocks == ~(phase["t1"] = "cancelled" /\ row["t1"] = "registered" /\ ~reported["t1"]
                  /\ windows["t1"] > 0 /\ row["t2"] = "registered" /\ ~reported["t2"])
Spec == Init /\ [][Next]_vars
====
