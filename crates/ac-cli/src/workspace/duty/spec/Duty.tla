---- MODULE Duty ----
EXTENDS Naturals, DutyRules

\* One standing condition, its reporter and the controller; Change and Tell come from the Lean
\* definition. The reporter sends what its check read, the controller applies reports in any
\* order or never, and a sight of lasting unknown also stands for the controller's own clock
\* finding the reporter silent. The reporter reads which occurrence is open and untold, and asks
\* the controller to post under a request key made from that occurrence alone; a request can be
\* delivered again at any time. A restarted reporter forgets what it read and sent, and a restarted
\* controller keeps only what it stored. A report of fine says whether fine has settled. Fault
\* names a deliberately broken variant; "none" is the implementation. The request key alone
\* carries the once-only checks here: the model lets the reporter ask again for an occurrence that
\* was told, and Lean's rule for telling is what forbids that.
CONSTANTS Reports, Tries, Restarts, Fault
Sights == {"ok", "attention", "unknown", "silent", "absent"}

VARIABLES taken, flying, active, number, fines, last, keys, posts, believed, tries, mail, restarts
vars == <<taken, flying, active, number, fines, last, keys, posts, believed, tries, mail, restarts>>

Init == /\ taken = 0
        /\ flying = {}
        /\ active = FALSE
        /\ number = 0
        /\ fines = 0
        /\ last = <<"none", FALSE>>
        /\ keys = {}
        /\ posts = [n \in 1..Reports |-> 0]
        /\ believed = {}
        /\ tries = 0
        /\ mail = {}
        /\ restarts = 0

Report == /\ taken < Reports
          /\ taken' = taken + 1
          /\ \E seen \in Sights, lasted \in BOOLEAN, settled \in BOOLEAN :
               flying' = flying \cup {<<taken + 1, seen, lasted, settled>>}
          /\ UNCHANGED <<active, number, fines, last, keys, posts, believed, tries, mail, restarts>>

Lose == /\ \E report \in flying : flying' = flying \ {report}
        /\ UNCHANGED <<taken, active, number, fines, last, keys, posts, believed, tries, mail, restarts>>

Ends(seen, settled) == seen = "absent" \/ (seen = "ok" /\ settled)

Rule(seen, lasted, settled) ==
  CASE Fault = "unknown_ends" /\ active /\ seen = "unknown" -> "finish"
    [] Fault = "flap_ends" /\ active /\ seen = "ok" -> "finish"
    [] Fault = "never_ends" /\ Change(active, seen, lasted, settled) = "finish" -> "none"
    [] OTHER -> Change(active, seen, lasted, settled)

Sight == \E report \in flying :
           LET rule == Rule(report[2], report[3], report[4]) IN
           /\ flying' = flying \ {report}
           /\ active' = CASE rule = "begin" -> TRUE [] rule = "finish" -> FALSE [] OTHER -> active
           /\ number' = IF rule = "begin" THEN number + 1 ELSE number
           /\ fines' = IF active /\ Ends(report[2], report[4]) THEN fines + 1 ELSE fines
           /\ last' = <<report[2], report[4]>>
           /\ UNCHANGED <<taken, keys, posts, believed, tries, mail, restarts>>

\* The reporter reads the open occurrence from a receipt and decides whom to tell.
Read == /\ \E owned, fallback \in BOOLEAN : Tell(active, number \in {key[1] : key \in keys}, owned, fallback) # "nothing"
        /\ believed' = believed \cup {number}
        /\ UNCHANGED <<taken, flying, active, number, fines, last, keys, posts, tries, mail, restarts>>

Key(n) == IF Fault = "fresh_key" THEN <<n, tries + 1>> ELSE <<n, 0>>

Send == /\ tries < Tries
        /\ \E n \in believed : mail' = mail \cup {Key(n)}
        /\ tries' = tries + 1
        /\ UNCHANGED <<taken, flying, active, number, fines, last, keys, posts, believed, restarts>>

\* The controller stores the key and the comment in one transaction; the request stays deliverable.
Post == /\ \E key \in mail \ keys :
             /\ keys' = keys \cup {key}
             /\ posts' = [posts EXCEPT ![key[1]] = @ + 1]
        /\ UNCHANGED <<taken, flying, active, number, fines, last, believed, tries, mail, restarts>>

RestartReporter == /\ restarts < Restarts
                   /\ restarts' = restarts + 1
                   /\ believed' = {}
                   /\ UNCHANGED <<taken, flying, active, number, fines, last, keys, posts, tries, mail>>

RestartController == /\ restarts < Restarts
                     /\ restarts' = restarts + 1
                     /\ keys' = IF Fault = "volatile_keys" THEN {} ELSE keys
                     /\ UNCHANGED <<taken, flying, active, number, fines, last, posts, believed, tries, mail>>

Next == Report \/ Lose \/ Sight \/ Read \/ Send \/ Post \/ RestartReporter \/ RestartController
Spec == Init /\ [][Next]_vars

OnePostPerOccurrence == \A n \in 1..Reports : posts[n] <= 1
NoPostWithoutOccurrence == \A n \in 1..Reports : posts[n] > 0 => n <= number
\* A new occurrence needs the one before it to have been reported fine for the settle time, or
\* dropped: neither unknown nor a shorter flap to fine ends one.
OnlySettledFineEnds == number <= fines + 1
\* Once settled fine or absence has been applied, nothing is left open.
SettledFineLeavesNothingOpen == Ends(last[1], last[2]) => ~active
====
