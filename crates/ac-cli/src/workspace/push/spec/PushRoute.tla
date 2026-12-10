---- MODULE PushRoute ----
EXTENDS Naturals, Sequences

\* One device, one event, two routes plus off, and two bounded attempts. Route
\* selection and starting a request hold the same lock as a route switch.
\* An unknown result is retained without retry: it may already be accepted.
\* Thus a crash can lose a notification if the request had not left the host.
\* HoldSelection and HoldUnknown are TRUE in the proposed implementation.
CONSTANTS HoldSelection, HoldUnknown
Routes == {"ac", "overlord", "off"}
VARIABLES route, lock, phase, selected, sends, maybeAccepted
vars == <<route, lock, phase, selected, sends, maybeAccepted>>

Init == /\ route = "ac" /\ lock = "free" /\ phase = "pending"
        /\ selected = "off" /\ sends = <<>> /\ maybeAccepted = <<>>

Select == /\ phase = "pending" /\ lock = "free" /\ route # "off"
          /\ Len(sends) < 2
          /\ selected' = route /\ phase' = "selected"
          /\ lock' = IF HoldSelection THEN "send" ELSE "free"
          /\ UNCHANGED <<route, sends, maybeAccepted>>

Switch == \E r \in Routes : /\ lock = "free" /\ r # route
          /\ route' = r /\ UNCHANGED <<lock, phase, selected, sends, maybeAccepted>>

Start == /\ phase = "selected" /\ (lock = "send" \/ ~HoldSelection)
         /\ sends' = Append(sends, <<selected, route>>)
         /\ phase' = "inflight" /\ lock' = "send"
         /\ UNCHANGED <<route, selected, maybeAccepted>>

Success == /\ phase = "inflight" /\ phase' = "done" /\ lock' = "free"
           /\ maybeAccepted' = Append(maybeAccepted, selected)
           /\ UNCHANGED <<route, selected, sends>>
\* A definite rejection is safe to retry, including on a subsequently selected route.
Reject == /\ phase = "inflight" /\ phase' = "pending" /\ lock' = "free"
          /\ UNCHANGED <<route, selected, sends, maybeAccepted>>
Unknown == /\ phase = "inflight"
           /\ phase' = IF HoldUnknown THEN "uncertain" ELSE "pending"
           /\ lock' = "free" /\ maybeAccepted' = Append(maybeAccepted, selected)
           /\ UNCHANGED <<route, selected, sends>>

\* Before starting, a crash can reselect. In flight, it has an unknown result.
Crash == /\ phase \in {"selected", "inflight"}
         /\ phase' = IF phase = "selected" THEN "pending"
                     ELSE IF HoldUnknown THEN "uncertain" ELSE "pending"
         /\ maybeAccepted' = IF phase = "inflight" THEN Append(maybeAccepted, selected) ELSE maybeAccepted
         /\ lock' = "free" /\ selected' = "off"
         /\ UNCHANGED <<route, sends>>

Next == Select \/ Switch \/ Start \/ Success \/ Reject \/ Unknown \/ Crash
Spec == Init /\ [][Next]_vars

TypeOK == /\ route \in Routes /\ selected \in Routes
          /\ lock \in {"free", "send"}
          /\ phase \in {"pending", "selected", "inflight", "done", "uncertain"}
          /\ sends \in Seq(Routes \X Routes) /\ maybeAccepted \in Seq(Routes)
StartedOnSelectedRoute == \A n \in 1..Len(sends) : sends[n][1] = sends[n][2]
AtMostOnePossiblyAccepted == Len(maybeAccepted) <= 1
====
