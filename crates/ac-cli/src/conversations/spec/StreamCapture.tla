---- MODULE StreamCapture ----
EXTENDS Naturals, Sequences

\* One provider file, retained chunks, and pinned heads. Capture fixes a byte length, not an
\* assumed immutable file: the source can change or grow between bounded chunk transactions.
\* Before pinning, a fresh stable read of that exact length is compared to staged bytes.
CONSTANTS Max, CheckFence
Logs == UNION {[1..n -> {1, 2}] : n \in 1..Max}
Prefix(a, b) == Len(a) <= Len(b) /\ \A i \in 1..Len(a) : a[i] = b[i]
Take(a, n) == SubSeq(a, 1, n)
VARIABLES source, target, bytes, committed, heads, active
vars == <<source, target, bytes, committed, heads, active>>

Init == /\ source = <<1>> /\ target = 0 /\ bytes = <<>>
        /\ committed = <<>> /\ heads = {} /\ active = FALSE
Write == /\ \E s \in Logs : source' = s
         /\ UNCHANGED <<target, bytes, committed, heads, active>>
Start == /\ ~active /\ Len(committed) <= Len(source)
         /\ target' = Len(source) /\ bytes' = committed /\ active' = TRUE
         /\ UNCHANGED <<source, committed, heads>>
Advance == /\ active /\ Len(bytes) < target /\ Len(bytes) < Len(source)
           /\ bytes' = Append(bytes, source[Len(bytes) + 1])
           /\ UNCHANGED <<source, target, committed, heads, active>>
Pin == /\ active /\ Len(bytes) = target /\ target <= Len(source)
       /\ (CheckFence => bytes = Take(source, target))
       /\ committed' = bytes /\ heads' = heads \cup {<<Take(source, target), bytes>>}
       /\ active' = FALSE /\ UNCHANGED <<source, target, bytes>>
Crash == /\ active /\ active' = FALSE /\ bytes' = committed
         /\ UNCHANGED <<source, target, committed, heads>>
Next == Write \/ Start \/ Advance \/ Pin \/ Crash
Spec == Init /\ [][Next]_vars

\* Every pin matches the stable fresh prefix read at its publication, even if the file grew.
PinnedMatchesFence == \A h \in heads : h[1] = h[2]
\* A later commit cannot change any prior pinned bytes.
PinsRemainReadable == \A h \in heads : Prefix(h[2], committed)
====
