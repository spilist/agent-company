---- MODULE SerialLanding ----
EXTENDS Naturals
CONSTANT WaitForInstall
VARIABLES phase, base, main, installed
vars == <<phase, base, main, installed>>
Init == /\ phase = <<"waiting", "waiting">> /\ base = <<0, 0>>
        /\ main = 0 /\ installed = 0
Publish(i) ==
  /\ phase[i] = "waiting"
  /\ i = 1 \/ installed = 1 \/ (~WaitForInstall /\ main = 1)
  /\ phase' = [phase EXCEPT ![i] = "published"]
  /\ base' = [base EXCEPT ![i] = main]
  /\ UNCHANGED <<main, installed>>
Advance(i, before, after) ==
  /\ phase[i] = before
  /\ phase' = [phase EXCEPT ![i] = after]
  /\ UNCHANGED base
  /\ main' = IF after = "merged" THEN i ELSE main
  /\ installed' = IF after = "done" THEN i ELSE installed
Next == \E i \in 1..2 :
  Publish(i) \/ Advance(i, "published", "reserved") \/
  Advance(i, "reserved", "merged") \/ Advance(i, "merged", "verified") \/
  Advance(i, "verified", "installing") \/ Advance(i, "installing", "done")
OneTurn == phase[2] = "waiting" \/ (phase[1] = "done" /\ base[2] = 1)
Spec == Init /\ [][Next]_vars
====
