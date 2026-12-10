---- MODULE TerminalOpen ----
EXTENDS Naturals, FiniteSets

\* Two handlers of the same key can race, replay after a crash, or supply
\* different conversations. The durable INSERT is one atomic transaction.
CONSTANT UniqueInsert
Handlers == {"one", "two"}
Threads == {"alpha", "beta"}
None == "none"
VARIABLES bound, owner, phase, request, calls, created, status, returned
vars == <<bound, owner, phase, request, calls, created, status, returned>>

Init == /\ bound = None /\ owner = None
        /\ phase = [h \in Handlers |-> "new"]
        /\ request \in [Handlers -> Threads]
        /\ calls = 0 /\ created = FALSE /\ status = "absent"
        /\ returned = [h \in Handlers |-> None]

Reserve(h) == /\ phase[h] = "new"
              /\ IF bound = None \/ ~UniqueInsert
                    THEN /\ bound' = request[h] /\ owner' = h
                         /\ status' = "uncertain"
                         /\ phase' = [phase EXCEPT ![h] = "claimed"]
                         /\ UNCHANGED returned
                    ELSE /\ phase' = [phase EXCEPT ![h] = "done"]
                         /\ returned' = [returned EXCEPT ![h] =
                              IF request[h] = bound THEN status ELSE "conflict"]
                         /\ UNCHANGED <<bound, owner, status>>
              /\ UNCHANGED <<request, calls, created>>

Call(h) == /\ phase[h] = "claimed"
           /\ phase' = [phase EXCEPT ![h] = "called"]
           /\ calls' = calls + 1
           \* Even an unanswered call can have created a window.
           /\ created' \in {created, TRUE}
           /\ UNCHANGED <<bound, owner, request, status, returned>>

Success(h) == /\ phase[h] = "called" /\ created
              /\ phase' = [phase EXCEPT ![h] = "done"]
              /\ status' = "opened"
              /\ returned' = [returned EXCEPT ![h] = "opened"]
              /\ UNCHANGED <<bound, owner, request, calls, created>>

Crash(h) == /\ phase[h] \in {"claimed", "called"}
            /\ phase' = [phase EXCEPT ![h] = "done"]
            /\ UNCHANGED <<bound, owner, request, calls, created, status, returned>>

Next == \E h \in Handlers : Reserve(h) \/ Call(h) \/ Success(h) \/ Crash(h)
Spec == Init /\ [][Next]_vars
TypeOK == /\ bound \in Threads \cup {None} /\ owner \in Handlers \cup {None}
          /\ status \in {"absent", "uncertain", "opened"}
          /\ calls \in 0..2 /\ created \in BOOLEAN
AtMostOneCall == calls <= 1
BoundBeforeCall == calls > 0 => bound # None /\ owner # None
OpenedWasCreated == status = "opened" => created /\ calls = 1
NoMisboundReturn == \A h \in Handlers : returned[h] \in {"uncertain", "opened"} => request[h] = bound
====
