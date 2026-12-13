---- MODULE SerialLanding ----
EXTENDS Naturals, FiniteSets
CONSTANT WaitForInstall
VARIABLES phase, base, main, sent
vars == <<phase, base, main, sent>>
Reports == 1..2
Init == /\ phase = <<"decision", "checking">> /\ base = <<0, 0>>
        /\ main = 0 /\ sent = <<0, 0>>
Owners == {i \in Reports : phase[i] \in {"reserved", "uncertain", "merged", "installing"}}
Check(i) ==
  /\ phase[i] \in {"checking", "decision", "ready"}
  /\ phase' = [phase EXCEPT ![i] = "ready"]
  /\ base' = [base EXCEPT ![i] = main]
  /\ UNCHANGED <<main, sent>>
Advance(i, before, after) ==
  /\ phase[i] = before
  /\ phase' = [phase EXCEPT ![i] = after]
  /\ UNCHANGED base
  /\ main' = IF after = "merged" THEN i ELSE main
  /\ sent' = IF after = "uncertain" THEN [sent EXCEPT ![i] = @ + 1] ELSE sent
Reserve(i) ==
  /\ Owners = {} \/ (~WaitForInstall /\ main # 0)
  /\ base[i] = main
  /\ Advance(i, "ready", "reserved")
Next == \E i \in Reports :
  Check(i) \/ Reserve(i) \/ Advance(i, "reserved", "uncertain") \/
  Advance(i, "uncertain", "merged") \/ Advance(i, "merged", "installing") \/
  Advance(i, "installing", "done")
OneTurn == /\ Cardinality(Owners) <= 1
           /\ \A i \in Reports : sent[i] <= 1 /\
                (phase[i] \in {"reserved", "uncertain"} => base[i] = main)
Spec == Init /\ [][Next]_vars
====
