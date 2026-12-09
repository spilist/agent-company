---- MODULE Delivery ----
EXTENDS Naturals, FiniteSets

\* One session. An attempt is <<id, message>>; a request on the wire and a refusal also carry the
\* controller run that asked. RecordFirst, AnsweredUndo and Exclusive are TRUE in the product.
CONSTANTS Messages, Attempts, Runs, RecordFirst, AnsweredUndo, Exclusive
VARIABLES unread, next, recorded, hand, wire, refused, run, typed, seen, expired
vars == <<unread, next, recorded, hand, wire, refused, run, typed, seen, expired>>

InFlight == {a \in recorded : a \notin seen /\ a \notin expired}

Init == /\ unread = Messages /\ next = 1 /\ run = 1
        /\ recorded = {} /\ hand = {} /\ wire = {} /\ refused = {} /\ typed = {} /\ seen = {} /\ expired = {}

Record(a) == recorded' = recorded \cup {a} /\ unread' = unread \ {a[2]} /\ UNCHANGED wire
Send(a) == wire' = wire \cup {<<a, run>>} /\ UNCHANGED <<recorded, unread>>

Claim == \E m \in unread : LET a == <<next, m>> IN
    /\ next <= Attempts /\ hand = {} /\ (Exclusive => InFlight = {})
    /\ hand' = {a} /\ next' = next + 1
    /\ IF RecordFirst THEN Record(a) ELSE Send(a)
    /\ UNCHANGED <<refused, run, typed, seen, expired>>

Finish == \E a \in hand :
    /\ hand' = {}
    /\ IF RecordFirst THEN Send(a) ELSE Record(a)
    /\ UNCHANGED <<next, refused, run, typed, seen, expired>>

Stop == /\ run < Runs /\ run' = run + 1 /\ hand' = {}
        /\ UNCHANGED <<unread, next, recorded, wire, refused, typed, seen, expired>>

\* Overlord answers a request at any later time: it types the text or refuses it with 409.
Type == \E r \in wire : /\ wire' = wire \ {r} /\ typed' = typed \cup {r[1]}
                        /\ UNCHANGED <<unread, next, recorded, hand, refused, run, seen, expired>>
Refuse == \E r \in wire : /\ wire' = wire \ {r} /\ refused' = refused \cup {r}
                          /\ UNCHANGED <<unread, next, recorded, hand, run, typed, seen, expired>>

\* Only a refusal read by the run that asked returns the messages to pending.
Undo == \E r \in (IF AnsweredUndo THEN refused ELSE wire) :
    /\ r[2] = run /\ r[1] \in recorded
    /\ recorded' = recorded \ {r[1]} /\ unread' = unread \cup {r[1][2]}
    /\ refused' = refused \ {r}
    /\ UNCHANGED <<next, hand, wire, run, typed, seen, expired>>

See == \E a \in typed \cap recorded : /\ seen' = seen \cup {a}
    /\ UNCHANGED <<unread, next, recorded, hand, wire, refused, run, typed, expired>>
Expire == \E a \in recorded : /\ expired' = expired \cup {a}
    /\ UNCHANGED <<unread, next, recorded, hand, wire, refused, run, typed, seen>>

Next == Claim \/ Finish \/ Stop \/ Type \/ Refuse \/ Undo \/ See \/ Expire
Spec == Init /\ [][Next]_vars

TypedOnce == \A m \in Messages : Cardinality({a \in typed : a[2] = m}) <= 1
RecordedBeforeTyped == typed \subseteq recorded
OneInFlight == Cardinality(InFlight) <= 1
====
