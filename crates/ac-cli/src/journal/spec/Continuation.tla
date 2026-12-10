---- MODULE Continuation ----
EXTENDS Naturals, FiniteSets

\* Two supervisors can observe the same waiting generation. Each report
\* reserves its own merge and the installs share one lane. The durable
\* per-task fence records one revision, rechecks it before merge or
\* enqueue, and holds through installation. It assumes the remote starts
\* unqueued. A queue entry without a local attempt and fence is
\* an unprotected observation and must be refused; it is outside this
\* reachable state model.
CONSTANTS ReserveWorkers, FenceTask, ObserveBeforeRetry
Tasks == {"a", "b"}
Starters == {"one", "two"}
None == "none"
VARIABLES worker, stage, started, lane, phase, revision, basis, installed, installedBasis, remoteMerged, mergeCount, iLane, mainRed, rerunDone, reviewPassed
vars == <<worker, stage, started, lane, phase, revision, basis, installed, installedBasis, remoteMerged, mergeCount, iLane, mainRed, rerunDone, reviewPassed>>

Init == /\ worker = [t \in Tasks |-> None]
        /\ stage = [s \in Starters |-> "new"]
        /\ started = {}
        /\ lane = None /\ phase = [t \in Tasks |-> "idle"]
        /\ revision = [t \in Tasks |-> 0] /\ basis = [t \in Tasks |-> 0]
        /\ installed = None /\ installedBasis = 0
        /\ remoteMerged = [t \in Tasks |-> FALSE] /\ mergeCount = [t \in Tasks |-> 0]
        /\ iLane = None /\ mainRed = FALSE /\ rerunDone = [t \in Tasks |-> FALSE]
        /\ reviewPassed = [t \in Tasks |-> FALSE]
Read(s) == /\ stage[s] = "new" /\ worker["a"] = None
           /\ stage' = [stage EXCEPT ![s] = "read"]
           /\ UNCHANGED <<worker, started, lane, phase, revision, basis, installed, installedBasis, remoteMerged, mergeCount, iLane, mainRed, rerunDone, reviewPassed>>
Start(s) == /\ stage[s] = "read" /\ (ReserveWorkers => worker["a"] = None)
            /\ worker' = [worker EXCEPT !["a"] = s]
            /\ stage' = [stage EXCEPT ![s] = "started"]
            /\ started' = started \cup {s}
            /\ UNCHANGED <<lane, phase, revision, basis, installed, installedBasis, remoteMerged, mergeCount, iLane, mainRed, rerunDone, reviewPassed>>
Reserve(t) == /\ phase[t] = "idle" /\ revision[t] = basis[t]
              /\ phase' = [phase EXCEPT ![t] = "reserved"]
              /\ UNCHANGED <<worker, stage, started, lane, revision, basis, installed, installedBasis, remoteMerged, mergeCount, iLane, mainRed, rerunDone, reviewPassed>>
BeginMerge(t) == /\ phase[t] = "reserved" /\ revision[t] = basis[t] /\ ~mainRed /\ reviewPassed[t]
                 /\ phase' = [phase EXCEPT ![t] = "merging"]
                 /\ UNCHANGED <<worker, stage, started, lane, revision, basis, installed, installedBasis, remoteMerged, mergeCount, iLane, mainRed, rerunDone, reviewPassed>>
Merge(t, response) == /\ phase[t] = "merging" /\ mergeCount[t] < 2
                      /\ (ObserveBeforeRetry => ~remoteMerged[t])
                      /\ remoteMerged' = [remoteMerged EXCEPT ![t] = TRUE]
                      /\ mergeCount' = [mergeCount EXCEPT ![t] = mergeCount[t] + 1]
                      /\ phase' = [phase EXCEPT ![t] = IF response THEN "merged" ELSE "merging"]
                      /\ UNCHANGED <<worker, stage, started, lane, revision, basis, installed, installedBasis, iLane, mainRed, rerunDone, reviewPassed>>
Reconcile(t) == /\ phase[t] = "merging" /\ remoteMerged[t]
                /\ phase' = [phase EXCEPT ![t] = "merged"]
                /\ UNCHANGED <<worker, stage, started, lane, revision, basis, installed, installedBasis, remoteMerged, mergeCount, iLane, mainRed, rerunDone, reviewPassed>>
LaunchInstall(t) == /\ phase[t] = "merged" /\ revision[t] = basis[t] /\ iLane = None
                    /\ iLane' = t /\ phase' = [phase EXCEPT ![t] = "installing"]
                    /\ UNCHANGED <<worker, stage, started, lane, revision, basis, installed, installedBasis, remoteMerged, mergeCount, mainRed, rerunDone, reviewPassed>>
Install(t) == /\ phase[t] = "installing" /\ iLane = t /\ revision[t] = basis[t]
              /\ phase' = [phase EXCEPT ![t] = "installed"] /\ installed' = t /\ installedBasis' = basis[t] /\ iLane' = None
              /\ UNCHANGED <<worker, stage, started, lane, revision, basis, remoteMerged, mergeCount, mainRed, rerunDone, reviewPassed>>
Rerun(t) == /\ phase[t] = "merging" /\ ~rerunDone[t]
            /\ rerunDone' = [rerunDone EXCEPT ![t] = TRUE]
            /\ UNCHANGED <<worker, stage, started, lane, phase, revision, basis, installed, installedBasis, remoteMerged, mergeCount, iLane, mainRed, reviewPassed>>
ReviewPassed(t) == /\ phase[t] = "reserved" /\ ~reviewPassed[t]
            /\ reviewPassed' = [reviewPassed EXCEPT ![t] = TRUE]
            /\ UNCHANGED <<worker, stage, started, lane, phase, revision, basis, installed, installedBasis, remoteMerged, mergeCount, iLane, mainRed, rerunDone>>
SetRed == /\ mainRed' = TRUE
          /\ UNCHANGED <<worker, stage, started, lane, phase, revision, basis, installed, installedBasis, remoteMerged, mergeCount, iLane, rerunDone, reviewPassed>>
SetGreen == /\ mainRed' = FALSE
            /\ UNCHANGED <<worker, stage, started, lane, phase, revision, basis, installed, installedBasis, remoteMerged, mergeCount, iLane, rerunDone, reviewPassed>>
Mutate(t) == /\ revision[t] = 0
             /\ (FenceTask => phase[t] = "idle" \/ phase[t] = "reserved")
             /\ revision' = [revision EXCEPT ![t] = 1]
             /\ UNCHANGED <<worker, stage, started, lane, phase, basis, installed, installedBasis, remoteMerged, mergeCount, iLane, mainRed, rerunDone, reviewPassed>>
\* Crashes lose local observations, never the durable reservation or recorded effect.
Crash == UNCHANGED vars
Next == (\E s \in Starters : Read(s) \/ Start(s))
        \/ (\E t \in Tasks : Reserve(t) \/ Mutate(t) \/ ReviewPassed(t) \/ BeginMerge(t) \/ (\E response \in BOOLEAN : Merge(t, response)) \/ Reconcile(t) \/ LaunchInstall(t) \/ Install(t) \/ Rerun(t))
        \/ SetRed \/ SetGreen \/ Crash
TypeOK == /\ lane \in Tasks \cup {None} /\ installed \in Tasks \cup {None} /\ iLane \in Tasks \cup {None}
          /\ phase \in [Tasks -> {"idle", "reserved", "merging", "merged", "installing", "installed"}]
          /\ revision \in [Tasks -> 0..1] /\ worker \in [Tasks -> Starters \cup {None}]
          /\ remoteMerged \in [Tasks -> BOOLEAN] /\ mergeCount \in [Tasks -> 0..2]
          /\ mainRed \in BOOLEAN /\ rerunDone \in [Tasks -> BOOLEAN] /\ reviewPassed \in [Tasks -> BOOLEAN]
ReviewBeforeMerge == \A t \in Tasks : phase[t] \in {"merging", "merged", "installing", "installed"} => reviewPassed[t]
NoDuplicateMerge == \A t \in Tasks : mergeCount[t] <= 1
OneWorkerPerGeneration == Cardinality(started) <= 1
InstallUsesReservedRevision == installed = None \/ revision[installed] = installedBasis
SerialInstall == \A t \in Tasks : phase[t] = "installing" => iLane = t
Spec == Init /\ [][Next]_vars
====
