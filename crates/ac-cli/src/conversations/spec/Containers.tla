---- MODULE Containers ----
EXTENDS Naturals, Sequences, ContainersRules

\* One growing source log, its container and two importers; StoreAction comes from the Lean rule.
\* Byte i of the log has value i, so a container is right exactly where position i holds i.
\* An import reads the log, takes the archive's write lock, reads the committed length, writes the
\* bytes past it at their own offsets, syncs the file and only then commits the new length and the
\* snapshot record in one database transaction. An importer can vanish at any step, and the machine
\* can lose power: every write since the last sync then survives or not, byte by byte.
\* The database commit is taken as atomic and durable. Bytes that power loss left past the
\* committed length and that differ from the log make the action apart: the snapshot goes to
\* another file, which Restore.tla models together with rewritten sources and restored databases.
\* Locked, AtOffset and SyncFirst are TRUE in the implementation; each Containers-VARIANT.cfg sets
\* one to FALSE and names the invariant that TLC must then report violated.
CONSTANTS Max, Locked, AtOffset, SyncFirst
Importers == {"a", "b"}

VARIABLES source, file, disk, length, records, lock, pc, taken, cursor, plan
vars == <<source, file, disk, length, records, lock, pc, taken, cursor, plan>>

Order(stored, incoming) ==
  IF stored < incoming THEN "less" ELSE IF stored = incoming THEN "equal" ELSE "greater"
Larger(a, b) == IF a < b THEN b ELSE a
Put(bytes, position) ==
  [i \in 1..Larger(Len(bytes), position) |->
    IF i = position THEN position ELSE IF i <= Len(bytes) THEN bytes[i] ELSE 0]

Smaller(a, b) == IF a < b THEN a ELSE b
TailAgrees(n) == \A i \in (length + 1)..Smaller(Len(file), n) : file[i] = i

Init == /\ source = 0
        /\ file = <<>>
        /\ disk = <<>>
        /\ length = 0
        /\ records = {}
        /\ lock = "none"
        /\ pc = [p \in Importers |-> "idle"]
        /\ taken = [p \in Importers |-> 0]
        /\ cursor = [p \in Importers |-> 0]
        /\ plan = [p \in Importers |-> "known"]

Grow == /\ source < Max
        /\ source' = source + 1
        /\ UNCHANGED <<file, disk, length, records, lock, pc, taken, cursor, plan>>

Read(p) == /\ pc[p] = "idle" /\ source > 0
           /\ taken' = [taken EXCEPT ![p] = source]
           /\ pc' = [pc EXCEPT ![p] = "read"]
           /\ UNCHANGED <<source, file, disk, length, records, lock, cursor, plan>>

Begin(p) == /\ pc[p] = "read"
            /\ Locked => lock = "none"
            /\ lock' = IF Locked THEN p ELSE lock
            /\ cursor' = [cursor EXCEPT ![p] = length]
            /\ plan' = [plan EXCEPT ![p] =
                 StoreAction(taken[p] \in records, length > 0, Order(length, taken[p]), TRUE,
                   PastOf(Order(Len(file), length), TailAgrees(taken[p])))]
            /\ pc' = [pc EXCEPT ![p] = "locked"]
            /\ UNCHANGED <<source, file, disk, length, records, taken>>

Release(p) == lock' = IF lock = p THEN "none" ELSE lock
Appends(p) == plan[p] \in {"extend", "open"}

Write(p) == /\ pc[p] = "locked" /\ Appends(p) /\ cursor[p] < taken[p] /\ Len(file) < 2 * Max
            /\ file' = IF AtOffset THEN Put(file, cursor[p] + 1) ELSE Append(file, cursor[p] + 1)
            /\ cursor' = [cursor EXCEPT ![p] = cursor[p] + 1]
            /\ UNCHANGED <<source, disk, length, records, lock, pc, taken, plan>>

Sync(p) == /\ pc[p] = "locked" /\ Appends(p) /\ cursor[p] = taken[p]
           /\ disk' = file
           /\ pc' = [pc EXCEPT ![p] = "synced"]
           /\ UNCHANGED <<source, file, length, records, lock, taken, cursor, plan>>

Commit(p) == /\ \/ pc[p] = "synced"
                \/ pc[p] = "locked" /\ ~Appends(p)
                \/ pc[p] = "locked" /\ ~SyncFirst /\ cursor[p] = taken[p]
             /\ length' = IF Appends(p) THEN taken[p] ELSE length
             /\ records' = IF plan[p] \in {"apart", "damaged"} THEN records ELSE records \cup {taken[p]}
             /\ Release(p)
             /\ pc' = [pc EXCEPT ![p] = "idle"]
             /\ UNCHANGED <<source, file, disk, taken, cursor, plan>>

\* The importer is gone; its transaction rolls back and what it wrote into the file stays.
Vanish(p) == /\ pc[p] # "idle"
             /\ Release(p)
             /\ pc' = [pc EXCEPT ![p] = "idle"]
             /\ UNCHANGED <<source, file, disk, length, records, taken, cursor, plan>>

PowerLoss == /\ \E size \in Len(disk)..Len(file) : \E kept \in SUBSET (1..size) :
                  file' = [i \in 1..size |->
                    IF i \in kept THEN file[i] ELSE IF i <= Len(disk) THEN disk[i] ELSE 0]
             /\ disk' = file'
             /\ lock' = "none"
             /\ pc' = [p \in Importers |-> "idle"]
             /\ UNCHANGED <<source, length, records, taken, cursor, plan>>

Next == Grow \/ PowerLoss \/ \E p \in Importers :
          Read(p) \/ Begin(p) \/ Write(p) \/ Sync(p) \/ Commit(p) \/ Vanish(p)
Spec == Init /\ [][Next]_vars

Whole(n) == n <= Len(file) /\ \A i \in 1..n : file[i] = i
\* Every recorded snapshot is the first n bytes of the log, also after a crash or power loss.
RecordedSnapshotReadable == \A n \in records : Whole(n)
\* The committed length never falls behind a recorded snapshot.
NoLostExtension == \A n \in records : n <= length
\* The committed container holds each byte of the log once, at its own position.
NoDuplicatedExtension == Whole(length)
\* What the database commits is already on disk.
CommittedIsDurable == length <= Len(disk) /\ \A i \in 1..length : disk[i] = i
====
