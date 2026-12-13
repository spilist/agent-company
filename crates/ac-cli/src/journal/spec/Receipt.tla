---- MODULE Receipt ----
EXTENDS Naturals, ReceiptRules
CONSTANT Expire
VARIABLES elapsed, suspended, server, observed, request
vars == <<elapsed, suspended, server, observed, request>>

\* One saved key, same actor and thread throughout. Start at commands fetch,
\* after the draft write. A server commit can outlive its client's request.
Init == /\ elapsed = 0 /\ suspended = FALSE /\ server = "in transit"
        /\ observed = FALSE /\ request = "active"

ServerStep == /\ server # "stored"
              /\ server' = IF server = "in transit" THEN "received" ELSE "stored"
              /\ UNCHANGED <<elapsed, suspended, observed, request>>

\* Neither the network nor the browser owes progress while suspended.
PauseOrResume == /\ suspended' = ~suspended
                 /\ UNCHANGED <<elapsed, server, observed, request>>

\* Sample one second of active time, assuming prompt timer dispatch,
\* abort handling and rendering at the deadline. No wall-clock bound.
Tick == /\ ~suspended /\ request = "active" /\ elapsed < ReceiptTimeoutMs
        /\ elapsed' = IF elapsed + 1000 < ReceiptTimeoutMs THEN elapsed + 1000 ELSE ReceiptTimeoutMs
        /\ request' = IF Expire /\ elapsed' = ReceiptTimeoutMs THEN "unknown" ELSE request
        /\ UNCHANGED <<suspended, server, observed>>

\* A state refresh may show the stored comment before a receipt, or after timeout.
Observe == /\ ~suspended /\ server = "stored" /\ ~observed /\ observed' = TRUE
           /\ UNCHANGED <<elapsed, suspended, server, request>>
Finish == /\ ~suspended /\ request = "active"
          /\ request' \in (IF server = "stored" THEN {"saved", "unknown"} ELSE {"unknown"})
          /\ UNCHANGED <<elapsed, suspended, server, observed>>

Next == ServerStep \/ PauseOrResume \/ Tick \/ Observe \/ Finish
Spec == Init /\ [][Next]_vars /\ WF_vars(Tick)
Recoverable == elapsed = ReceiptTimeoutMs /\ ~observed =>
               Unknown(observed, request = "saved", request = "active")
Settles == (<>[](~suspended)) => <>(request # "active")
====
