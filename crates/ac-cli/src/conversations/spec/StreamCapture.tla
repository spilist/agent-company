---- MODULE StreamCapture ----
EXTENDS Naturals, Sequences

\* One append-only provider file and the chunks, cursor, and pinned heads in one transaction.
\* The provider may rewrite while a capture is in flight. A capture resumes only from retained
\* bytes that match its new fenced source; each step compares the source fence before commit.
CONSTANTS Max, CheckPrefix, CheckFence
Logs == UNION {[1..n -> {1, 2}] : n \in 1..Max}
Prefix(a, b) == Len(a) <= Len(b) /\ \A i \in 1..Len(a) : a[i] = b[i]
VARIABLES source, target, bytes, committed, heads, active
vars == <<source, target, bytes, committed, heads, active>>

Init == /\ source = <<1>> /\ target = <<>> /\ bytes = <<>>
        /\ committed = <<>> /\ heads = {} /\ active = FALSE
Write == /\ \E s \in Logs : source' = s
         /\ UNCHANGED <<target, bytes, committed, heads, active>>
Start == /\ ~active /\ (CheckPrefix => Prefix(committed, source))
         /\ target' = source /\ bytes' = committed /\ active' = TRUE
         /\ UNCHANGED <<source, committed, heads>>
Advance == /\ active /\ Len(bytes) < Len(target) /\ Len(bytes) < Len(source)
           /\ (CheckFence => source = target)
           /\ bytes' = Append(bytes, source[Len(bytes) + 1])
           /\ UNCHANGED <<source, target, committed, heads, active>>
Pin == /\ active /\ Len(bytes) = Len(target)
       /\ (CheckFence => source = target)
       /\ committed' = bytes /\ heads' = heads \cup {<<target, bytes>>}
       /\ active' = FALSE /\ UNCHANGED <<source, target, bytes>>
Crash == /\ active /\ active' = FALSE /\ bytes' = committed
         /\ UNCHANGED <<source, target, committed, heads>>
Next == Write \/ Start \/ Advance \/ Pin \/ Crash
Spec == Init /\ [][Next]_vars

\* Every committed pin is exactly the source head that was fenced for that capture.
PinnedMatchesFence == \A h \in heads : h[1] = h[2]
\* A later commit cannot change any prior pinned bytes.
PinsRemainReadable == \A h \in heads : Prefix(h[2], committed)
====
