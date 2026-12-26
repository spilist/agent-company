---- MODULE Restore ----
EXTENDS Naturals, Sequences, ContainersRules

\* One source log, the container files on disk and a database that can be put back to an earlier
\* state while the files stay, as a restored backup does; StoreAction and PastOf come from the
\* Lean rule. The log may grow or be rewritten into any other log. An import decides from the
\* database's record of the source's container and from what that file holds past the recorded
\* length, writes, and commits or vanishes before its commit. ever holds every snapshot any
\* database state recorded. FreshAboveDisk and CompareTail are TRUE in the implementation; each
\* Restore-VARIANT.cfg sets one to FALSE and names the invariant that TLC must then report violated.
CONSTANTS Max, Files, FreshAboveDisk, CompareTail
Logs == UNION {[1..n -> {1, 2}] : n \in 1..Max}
Empty == [rows |-> [i \in 1..Files |-> 0], records |-> {}, head |-> 0]

VARIABLES source, files, db, backup, ever
vars == <<source, files, db, backup, ever>>

Order(stored, incoming) ==
  IF stored < incoming THEN "less" ELSE IF stored = incoming THEN "equal" ELSE "greater"
Prefix(a, b) == Len(a) <= Len(b) /\ \A i \in 1..Len(a) : a[i] = b[i]
Agree(a, b) == Prefix(a, b) \/ Prefix(b, a)
Take(bytes, n) == SubSeq(bytes, 1, n)
Drop(bytes, n) == SubSeq(bytes, n + 1, Len(bytes))
Highest(numbers) == IF numbers = {} THEN 0 ELSE CHOOSE x \in numbers : \A y \in numbers : y <= x
OnDisk == {i \in 1..Files : files[i] # <<>>}
Rows == {i \in 1..Files : db.rows[i] # 0}

Init == /\ source = <<1>>
        /\ files = [i \in 1..Files |-> <<>>]
        /\ db = Empty
        /\ backup = Empty
        /\ ever = {}

Write == /\ \E log \in Logs : source' = log
         /\ UNCHANGED <<files, db, backup, ever>>

Backup == backup' = db /\ UNCHANGED <<source, files, db, ever>>
Restore == db' = backup /\ UNCHANGED <<source, files, backup, ever>>

Commit(id, commits) ==
  IF commits
  THEN /\ db' = [rows |-> [db.rows EXCEPT ![id] = Len(source)],
                 records |-> db.records \cup {<<id, source>>}, head |-> id]
       /\ ever' = ever \cup {<<id, source>>}
  ELSE UNCHANGED <<db, ever>>

Import(commits) ==
  LET t == db.head
      stored == IF t = 0 THEN 0 ELSE db.rows[t]
      file == IF t = 0 THEN <<>> ELSE files[t]
      tail == IF CompareTail THEN Agree(Drop(file, stored), Drop(source, stored)) ELSE TRUE
      past == IF CompareTail \/ Len(file) < stored
              THEN PastOf(Order(Len(file), stored), tail) ELSE "nothing"
      agrees == Len(file) >= stored /\ Agree(Take(file, stored), source)
      action == StoreAction(\E r \in db.records : r[2] = source, t # 0,
                  Order(stored, Len(source)), agrees, past)
      next == Highest(IF FreshAboveDisk THEN OnDisk \cup Rows ELSE Rows) + 1
  IN /\ UNCHANGED <<source, backup>>
     /\ CASE action \in {"known", "damaged"} -> UNCHANGED <<files, db, ever>>
          [] action \in {"refer", "bylength"} -> UNCHANGED files /\ Commit(t, commits)
          [] action = "extend" ->
               /\ files' = [files EXCEPT ![t] =
                    IF CompareTail THEN file \o Drop(source, Len(file))
                    ELSE Take(file, stored) \o Drop(source, stored)]
               /\ Commit(t, commits)
          [] action \in {"open", "apart"} ->
               /\ next <= Files
               /\ files' = [files EXCEPT ![next] = source]
               /\ Commit(next, commits)

Next == Write \/ Backup \/ Restore \/ \E commits \in BOOLEAN : Import(commits)
Spec == Init /\ [][Next]_vars

\* No snapshot that any database state recorded is ever overwritten with different bytes.
NoRecordedPrefixOverwritten == \A r \in ever : Prefix(r[2], files[r[1]])
\* What the current database records is readable, whichever state it was put back to.
RestoredDatabaseReadable == \A r \in db.records : Prefix(r[2], files[r[1]])
====
