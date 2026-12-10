---- MODULE Rotation ----
EXTENDS Naturals, FiniteSets

\* Models two starters sharing the SQLite cursor while the operator can disable an entry.
\* The JSON file is read under the database lock, but the editor does not take that lock.
CONSTANTS LockSelections
Starters == {"one", "two"}
Agents == {"a", "b"}
None == "none"
VARIABLES lock, stage, enabled, cursor, seenCursor, seenEnabled, chosen, ordered, currentEnabled
vars == <<lock, stage, enabled, cursor, seenCursor, seenEnabled, chosen, ordered, currentEnabled>>

Init == /\ lock = None
        /\ stage = [s \in Starters |-> "new"]
        /\ enabled = Agents /\ cursor = None
        /\ seenCursor = [s \in Starters |-> None]
        /\ seenEnabled = [s \in Starters |-> {}]
        /\ chosen = [s \in Starters |-> None]
        /\ ordered = TRUE /\ currentEnabled = TRUE

Acquire(s) == /\ stage[s] = "new"
              /\ (LockSelections => lock = None)
              /\ lock' = IF LockSelections THEN s ELSE lock
              /\ stage' = [stage EXCEPT ![s] = "locked"]
              /\ UNCHANGED <<enabled, cursor, seenCursor, seenEnabled, chosen, ordered, currentEnabled>>

Pick(last, allowed) == IF last = "a" /\ "b" \in allowed THEN "b"
                      ELSE IF "a" \in allowed THEN "a"
                      ELSE IF "b" \in allowed THEN "b"
                      ELSE None
Read(s) == /\ stage[s] = "locked"
           /\ stage' = [stage EXCEPT ![s] = "read"]
           /\ seenCursor' = [seenCursor EXCEPT ![s] = cursor]
           /\ seenEnabled' = [seenEnabled EXCEPT ![s] = enabled]
           /\ chosen' = [chosen EXCEPT ![s] = Pick(cursor, enabled)]
           /\ UNCHANGED <<lock, enabled, cursor, ordered, currentEnabled>>

Commit(s) == /\ stage[s] = "read" /\ chosen[s] # None
             /\ stage' = [stage EXCEPT ![s] = "done"]
             /\ ordered' = (ordered /\ seenCursor[s] = cursor)
             /\ currentEnabled' = (currentEnabled /\ chosen[s] \in enabled)
             /\ cursor' = chosen[s]
             /\ lock' = IF LockSelections THEN None ELSE lock
             /\ UNCHANGED <<enabled, seenCursor, seenEnabled, chosen>>

Refuse(s) == /\ stage[s] = "read" /\ chosen[s] = None
             /\ stage' = [stage EXCEPT ![s] = "done"]
             /\ lock' = IF LockSelections THEN None ELSE lock
             /\ UNCHANGED <<enabled, cursor, seenCursor, seenEnabled, chosen, ordered, currentEnabled>>

Disable(a) == /\ a \in enabled /\ enabled' = enabled \ {a}
              /\ UNCHANGED <<lock, stage, cursor, seenCursor, seenEnabled, chosen, ordered, currentEnabled>>
Next == (\E s \in Starters : Acquire(s) \/ Read(s) \/ Commit(s) \/ Refuse(s))
        \/ (\E a \in Agents : Disable(a))

TypeOK == /\ lock \in Starters \cup {None} /\ enabled \subseteq Agents
          /\ cursor \in Agents \cup {None}
          /\ \A s \in Starters : /\ stage[s] \in {"new", "locked", "read", "done"}
                                  /\ chosen[s] \in Agents \cup {None}
                                  /\ seenEnabled[s] \subseteq Agents
SnapshotEligible == \A s \in Starters : chosen[s] # None => chosen[s] \in seenEnabled[s]
SerializedCursor == ordered
NoSelectionAfterDisable == currentEnabled
Spec == Init /\ [][Next]_vars
====
