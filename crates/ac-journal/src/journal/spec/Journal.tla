---- MODULE Journal ----
EXTENDS Naturals, FiniteSets, JournalRules
CONSTANT Limit
Actors == {"one", "two"}
Workers == {"one", "two"}
VARIABLES phase, revision, generation, mission, owner, report, reportBasis,
          assessed, views, grants
vars == <<phase, revision, generation, mission, owner, report, reportBasis,
          assessed, views, grants>>
Basis == [revision |-> revision, generation |-> generation, mission |-> mission]
View == [basis |-> Basis, report |-> report]
EmptyBasis == [revision |-> 0, generation |-> 0, mission |-> 0]
Init == /\ phase = "ready" /\ revision = 1 /\ generation = 0 /\ mission = 1
        /\ owner = "" /\ report = 0 /\ reportBasis = EmptyBasis /\ assessed = EmptyBasis
        /\ views = [a \in Actors |-> View] /\ grants = {}
Observe(a) == /\ views' = [views EXCEPT ![a] = View]
              /\ UNCHANGED <<phase, revision, generation, mission, owner, report,
                    reportBasis, assessed, grants>>
Facts(a) == [mission |-> views[a].basis.mission = mission,
             owner |-> owner = a,
             consumer |-> a = "two",
             report |-> report > 0 /\ views[a].report = report /\ reportBasis = Basis,
             evidence |-> TRUE, counterexample |-> TRUE,
             \* Another task's acceptance can release a wait at any moment; only the take fences it.
             released |-> TRUE, unheld |-> TRUE, other |-> TRUE]
Allowed(a, op) == /\ views[a].basis.revision = revision
                  /\ views[a].basis.generation = generation
                  /\ phase \in Rules[op].phases
                  /\ \A g \in Rules[op].guards : Facts(a)[g]
Commit(a, op) ==
    /\ Allowed(a, op)
    /\ (op \in {"claim", "resume"} => a \in Workers)
    /\ (Rules[op].revision => revision < Limit)
    /\ (Rules[op].generation => generation < Limit)
    /\ (op = "report" => report < Limit)
    /\ phase' = Rules[op].phase
    /\ revision' = revision + (IF Rules[op].revision THEN 1 ELSE 0)
    /\ generation' = generation + (IF Rules[op].generation THEN 1 ELSE 0)
    /\ owner' = IF Rules[op].clearOwner THEN "" ELSE IF op \in {"claim", "resume"} THEN a ELSE owner
    /\ report' = IF op = "report" THEN report + 1 ELSE report
    /\ reportBasis' = IF op = "report" THEN Basis ELSE reportBasis
    /\ assessed' = IF op = "accept" THEN reportBasis ELSE assessed
    /\ grants' = IF op \in {"claim", "resume"} THEN grants \cup {[actor |-> a, revision |-> revision, generation |-> generation']}
                 ELSE grants
    /\ UNCHANGED <<mission, views>>
RecoverReceipt == UNCHANGED vars
ReviseMission ==
    /\ mission < Limit /\ revision < Limit
    /\ mission' = mission + 1 /\ revision' = revision + 1
    /\ phase' = "ready" /\ owner' = ""
    /\ UNCHANGED <<generation, report, reportBasis, assessed, views, grants>>
Next == (\E a \in Actors : Observe(a) \/ (\E op \in Actions : Commit(a, op)))
        \/ ReviseMission \/ RecoverReceipt
TypeOK == /\ phase \in Phases /\ revision \in 1..Limit /\ generation \in 0..Limit
          /\ mission \in 1..Limit /\ owner \in Actors \cup {""}
SingleGeneration == Cardinality({g \in grants : g.revision = revision /\ g.generation = generation}) <= 1
CurrentAcceptance == phase = "accepted" => assessed = Basis /\ owner \in Workers /\ report > 0
OwnedWork == phase \in {"running", "waiting", "reported", "accepted"} => owner \in Workers
Spec == Init /\ [][Next]_vars
====
