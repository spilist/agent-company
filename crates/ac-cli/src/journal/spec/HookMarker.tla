---- MODULE HookMarker ----
EXTENDS Naturals

\* One marked supported main Bash invocation. Identity and registration checks are
\* independent; an unreadable marker is represented by matches = FALSE. The marker may
\* change before the hook observes it, and a registration may have an uncertain outcome.
CONSTANTS RequireMarker, RequireConfirmation
VARIABLES matches, confirmed, executed, unsafeExecution
vars == <<matches, confirmed, executed, unsafeExecution>>
Init == /\ matches = TRUE /\ confirmed = FALSE /\ executed = FALSE /\ unsafeExecution = FALSE
CorruptMarker == /\ matches /\ matches' = FALSE /\ UNCHANGED <<confirmed, executed, unsafeExecution>>
Confirm == /\ ~confirmed /\ confirmed' = TRUE /\ UNCHANGED <<matches, executed, unsafeExecution>>
Execute == /\ ~executed /\ (RequireMarker => matches) /\ (RequireConfirmation => confirmed)
           /\ executed' = TRUE /\ unsafeExecution' = (~matches \/ ~confirmed)
           /\ UNCHANGED <<matches, confirmed>>
Next == CorruptMarker \/ Confirm \/ Execute
Spec == Init /\ [][Next]_vars
MarkedHookExecutesOnlyWithMatchingConfirmedReceipt == ~unsafeExecution
====
