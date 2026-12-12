------------------- MODULE ConversationFold ---------------------
EXTENDS Naturals
CONSTANT Fence
VARIABLES messages, revision, saved, stale
vars == <<messages, revision, saved, stale>>

Init == /\ messages = 0 /\ revision = 0 /\ saved = 2 /\ stale = FALSE
Edit == /\ messages = 0 /\ messages' = 1
        /\ UNCHANGED <<revision, saved, stale>>

\* A browser can present an earlier snapshot, even after another browser
\* reopened the same messages. Reading both counters and writing is atomic.
Put(m, r, done) ==
    /\ revision < 3
    /\ m = messages
    /\ (Fence => r = revision)
    /\ revision' = revision + 1
    /\ saved' = IF done THEN m ELSE 2
    /\ stale' = (r # revision)
    /\ UNCHANGED messages

Next == Edit \/ (\E m \in 0..messages, r \in 0..revision, done \in BOOLEAN : Put(m, r, done))
Spec == Init /\ [][Next]_vars
CurrentWrite == ~stale
=================================================================
