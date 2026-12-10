---- MODULE SourceScope ----
EXTENDS Naturals

\* A later input can be a verified descendant and still have no authority to reveal its
\* text to a particular task. Scope is an independent fact; its policy is external here.
CONSTANT RequireScope
VARIABLES verified, scoped, sent, disclosedWithoutScope
vars == <<verified, scoped, sent, disclosedWithoutScope>>
Init == /\ verified = FALSE /\ scoped = FALSE /\ sent = FALSE /\ disclosedWithoutScope = FALSE
Verify == /\ ~verified /\ verified' = TRUE /\ UNCHANGED <<scoped, sent, disclosedWithoutScope>>
Grant == /\ ~scoped /\ scoped' = TRUE /\ UNCHANGED <<verified, sent, disclosedWithoutScope>>
Send == /\ verified /\ ~sent /\ (RequireScope => scoped)
        /\ sent' = TRUE /\ disclosedWithoutScope' = ~scoped
        /\ UNCHANGED <<verified, scoped>>
Next == Verify \/ Grant \/ Send
Spec == Init /\ [][Next]_vars
NoUnscopedText == ~disclosedWithoutScope
====
