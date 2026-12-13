---- MODULE Delivery ----
EXTENDS Integers, FiniteSets

\* One session. A message has texts numbered from 0, its original, to `latest`; an amendment adds
\* one. `held` is the text the session is recorded as holding of a message, None for nothing,
\* `read` the texts it read for itself with show, and `kept` the highest text it acknowledged by
\* hand. An attempt is <<id, message, text, corrects>>, where `corrects`
\* is what was held when it was recorded; a request on the wire and a refusal also carry the
\* controller run that asked. RecordFirst, AnsweredUndo, Exclusive, Guarded, AckRead, GiveBack, SendWhileDown,
\* OwnText and KeepRead are TRUE in the product. A hook's claim is one transaction that records the attempt and
\* answers its text. A request is answered within ten seconds and an attempt is in flight for
\* thirty, so a refusal is undone only while its attempt is in flight. One message with one
\* amendment gives two texts and two attempts, which is the least under which every broken variant
\* violates its invariant; messages couple only through InFlight.
CONSTANTS Messages, Attempts, Runs, Amendments, RecordFirst, AnsweredUndo, Exclusive, Guarded, AckRead, GiveBack, SendWhileDown, OwnText, KeepRead
VARIABLES latest, held, read, next, recorded, hand, wire, refused, run, typed, seen, expired, handed, kept, HostUp, typedDown
vars == <<latest, held, read, next, recorded, hand, wire, refused, run, typed, seen, expired, handed, kept, HostUp, typedDown>>

None == -1
InFlight == {a \in recorded : a \notin seen /\ a \notin expired}
Unread == {m \in Messages : held[m] < latest[m]}
Given(m) == read[m] \cup {a[3] : a \in {b \in recorded : b[2] = m}}

Init == /\ latest = [m \in Messages |-> 0] /\ held = [m \in Messages |-> None]
        /\ read = [m \in Messages |-> {}] /\ kept = [m \in Messages |-> None] /\ next = 1 /\ run = 1
        /\ recorded = {} /\ hand = {} /\ wire = {} /\ refused = {} /\ typed = {} /\ seen = {} /\ expired = {} /\ handed = {}
        /\ HostUp = TRUE /\ typedDown = FALSE

Record(a) == recorded' = recorded \cup {a} /\ held' = [held EXCEPT ![a[2]] = a[3]] /\ UNCHANGED wire
Send(a) == wire' = wire \cup {<<a, run>>} /\ UNCHANGED <<recorded, held, HostUp, typedDown>>

Claim == \E m \in Unread : LET a == <<next, m, latest[m], held[m]>> IN
    /\ next <= Attempts /\ hand = {} /\ (Exclusive => InFlight = {})
    /\ hand' = {a} /\ next' = next + 1
    /\ IF RecordFirst THEN Record(a) ELSE Send(a)
    /\ UNCHANGED <<latest, read, refused, run, typed, seen, expired, handed, kept, HostUp, typedDown>>

Hand == \E m \in Unread : LET a == <<next, m, latest[m], held[m]>> IN
    /\ next <= Attempts /\ (Guarded => InFlight = {})
    /\ Record(a) /\ handed' = handed \cup {a} /\ next' = next + 1
    /\ UNCHANGED <<latest, read, hand, refused, run, typed, seen, expired, kept, HostUp, typedDown>>

Finish == \E a \in hand :
    /\ hand' = {}
    /\ IF RecordFirst THEN Send(a) ELSE Record(a)
    /\ UNCHANGED <<latest, read, next, refused, run, typed, seen, expired, handed, kept, HostUp, typedDown>>

Stop == /\ run < Runs /\ run' = run + 1 /\ hand' = {}
        /\ UNCHANGED <<latest, held, read, next, recorded, wire, refused, typed, seen, expired, handed, kept, HostUp, typedDown>>

\* Overlord answers a request at any later time: it types the text or refuses it with 409.
Type == \E r \in wire : /\ wire' = wire \ {r} /\ typed' = typed \cup {r[1]}
                        /\ typedDown' = (typedDown \/ ~HostUp) /\ (SendWhileDown => HostUp)
                        /\ UNCHANGED <<latest, held, read, next, recorded, hand, refused, run, seen, expired, handed, kept, HostUp>>
Refuse == \E r \in wire : /\ wire' = wire \ {r} /\ refused' = refused \cup {r}
                          /\ UNCHANGED <<latest, held, read, next, recorded, hand, run, typed, seen, expired, handed, kept, HostUp, typedDown>>

\* Only a refusal read by the run that asked takes the attempt back, and with it only the text the
\* attempt gave: the session then holds what the attempt corrected, unless it holds another text,
\* and never less than the highest text it acknowledged by hand, even the refused text itself.
Undo == \E r \in (IF AnsweredUndo THEN refused ELSE wire) : LET a == r[1] IN
    /\ r[2] = run /\ a \in recorded /\ a \notin expired
    /\ recorded' = recorded \ {a}
    /\ held' = [held EXCEPT ![a[2]] = IF GiveBack /\ (OwnText => @ = a[3])
                                       THEN (IF KeepRead /\ a[4] < kept[a[2]] THEN kept[a[2]] ELSE a[4]) ELSE @]
    /\ refused' = refused \ {r}
    /\ UNCHANGED <<latest, read, next, hand, wire, run, typed, seen, expired, handed, kept, HostUp, typedDown>>

See == \E a \in typed \cap recorded : /\ seen' = seen \cup {a}
    /\ UNCHANGED <<latest, held, read, next, recorded, hand, wire, refused, run, typed, expired, handed, kept, HostUp, typedDown>>
Expire == \E a \in recorded : /\ expired' = expired \cup {a}
    /\ UNCHANGED <<latest, held, read, next, recorded, hand, wire, refused, run, typed, seen, handed, kept, HostUp, typedDown>>

\* The author amends a message; the session reads the latest text with show; and it acknowledges
\* by hand a text it read or was typed or handed, which never lowers what it holds.
Amend == \E m \in Messages :
    /\ latest[m] < Amendments /\ latest' = [latest EXCEPT ![m] = @ + 1]
    /\ UNCHANGED <<held, read, next, recorded, hand, wire, refused, run, typed, seen, expired, handed, kept, HostUp, typedDown>>
Show == \E m \in Messages :
    /\ read' = [read EXCEPT ![m] = @ \cup {latest[m]}]
    /\ UNCHANGED <<latest, held, next, recorded, hand, wire, refused, run, typed, seen, expired, handed, kept, HostUp, typedDown>>
Acknowledge == \E m \in Messages : \E v \in read[m] \cup {a[3] : a \in {b \in typed \cup handed : b[2] = m}} :
    /\ held' = [held EXCEPT ![m] = IF AckRead THEN (IF @ < v THEN v ELSE @) ELSE latest[m]]
    /\ kept' = [kept EXCEPT ![m] = IF @ < v THEN v ELSE @]
    /\ UNCHANGED <<latest, read, next, recorded, hand, wire, refused, run, typed, seen, expired, handed, HostUp, typedDown>>

Down == /\ HostUp /\ HostUp' = FALSE
        /\ UNCHANGED <<latest, held, read, next, recorded, hand, wire, refused, run, typed, seen, expired, handed, kept, typedDown>>
Up == /\ ~HostUp /\ HostUp' = TRUE
      /\ UNCHANGED <<latest, held, read, next, recorded, hand, wire, refused, run, typed, seen, expired, handed, kept, typedDown>>

Next == Claim \/ Hand \/ Finish \/ Stop \/ Type \/ Refuse \/ Undo \/ See \/ Expire \/ Amend \/ Show \/ Acknowledge \/ Down \/ Up
Spec == Init /\ [][Next]_vars

\* One text of a message is typed or handed at most once, so a correction arrives once.
TypedOnce == \A m \in Messages : \A v \in 0..Amendments :
    Cardinality({a \in typed \cup handed : a[2] = m /\ a[3] = v}) <= 1
RecordedBeforeTyped == typed \subseteq recorded
OneInFlight == Cardinality(InFlight) <= 1
\* A text recorded as held is one a recorded attempt gave or the session read for itself.
HeldWasGiven == \A m \in Messages : held[m] # None => held[m] \in Given(m)
\* A text acknowledged by hand is never taken back by the undo of a refusal.
HandKept == \A m \in Messages : kept[m] <= held[m]
\* Nothing is typed into the session while its host is down; a send while down is the one
\* broken variant, beside the seven that break the invariants above.
NeverTypedWhileDown == ~typedDown
====
