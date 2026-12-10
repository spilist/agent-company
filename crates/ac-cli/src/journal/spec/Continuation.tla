---- MODULE Continuation ----
EXTENDS Naturals, FiniteSets

\* Two supervisors can observe the same waiting generation. The durable integration lane
\* records one task revision, rechecks it before merge or enqueue, and fences through installation.
\* It assumes the remote starts unqueued. A queue entry without a local attempt and fence is
\* an unprotected observation and must be refused; it is outside this reachable state model.
CONSTANTS ReserveWorkers, FenceTask, ObserveBeforeRetry
Tasks == {"a", "b"}
Starters == {"one", "two"}
None == "none"
VARIABLES worker, stage, started, lane, phase, revision, basis, installed, installedBasis, remoteMerged, mergeCount
vars == <<worker, stage, started, lane, phase, revision, basis, installed, installedBasis, remoteMerged, mergeCount>>

Init == /\ worker = [t \in Tasks |-> None]
        /\ stage = [s \in Starters |-> "new"]
        /\ started = {}
        /\ lane = None /\ phase = "idle"
        /\ revision = [t \in Tasks |-> 0] /\ basis = 0
        /\ installed = None /\ installedBasis = 0
        /\ remoteMerged = FALSE /\ mergeCount = 0
Read(s) == /\ stage[s] = "new" /\ worker["a"] = None
           /\ stage' = [stage EXCEPT ![s] = "read"]
           /\ UNCHANGED <<worker, started, lane, phase, revision, basis, installed, installedBasis, remoteMerged, mergeCount>>
Start(s) == /\ stage[s] = "read" /\ (ReserveWorkers => worker["a"] = None)
            /\ worker' = [worker EXCEPT !["a"] = s]
            /\ stage' = [stage EXCEPT ![s] = "started"]
            /\ started' = started \cup {s}
            /\ UNCHANGED <<lane, phase, revision, basis, installed, installedBasis, remoteMerged, mergeCount>>
Reserve(t) == /\ lane = None /\ phase = "idle"
              /\ lane' = t /\ phase' = "reserved" /\ basis' = revision[t]
              /\ UNCHANGED <<worker, stage, started, revision, installed, installedBasis, remoteMerged, mergeCount>>
BeginMerge == /\ phase = "reserved" /\ revision[lane] = basis
              /\ phase' = "merging"
              /\ UNCHANGED <<worker, stage, started, lane, revision, basis, installed, installedBasis, remoteMerged, mergeCount>>
Merge(response) == /\ phase = "merging" /\ mergeCount < 2
                   /\ (ObserveBeforeRetry => ~remoteMerged)
                   /\ remoteMerged' = TRUE /\ mergeCount' = mergeCount + 1
                   /\ phase' = IF response THEN "merged" ELSE "merging"
                   /\ UNCHANGED <<worker, stage, started, lane, revision, basis, installed, installedBasis>>
Reconcile == /\ phase = "merging" /\ remoteMerged
             /\ phase' = "merged"
             /\ UNCHANGED <<worker, stage, started, lane, revision, basis, installed, installedBasis, remoteMerged, mergeCount>>
LaunchInstall == /\ phase = "merged" /\ revision[lane] = basis /\ phase' = "installing"
                 /\ UNCHANGED <<worker, stage, started, lane, revision, basis, installed, installedBasis, remoteMerged, mergeCount>>
Install == /\ phase = "installing"
           /\ phase' = "installed" /\ installed' = lane /\ installedBasis' = basis
           /\ UNCHANGED <<worker, stage, started, lane, revision, basis, remoteMerged, mergeCount>>
Mutate(t) == /\ revision[t] = 0
             /\ (FenceTask => lane # t \/ phase = "reserved")
             /\ revision' = [revision EXCEPT ![t] = 1]
             /\ UNCHANGED <<worker, stage, started, lane, phase, basis, installed, installedBasis, remoteMerged, mergeCount>>
\* Crashes lose local observations, never the durable reservation or recorded effect.
Crash == UNCHANGED vars
Next == (\E s \in Starters : Read(s) \/ Start(s))
        \/ (\E t \in Tasks : Reserve(t) \/ Mutate(t))
        \/ BeginMerge \/ (\E response \in BOOLEAN : Merge(response)) \/ Reconcile \/ LaunchInstall \/ Install \/ Crash
TypeOK == /\ lane \in Tasks \cup {None} /\ installed \in Tasks \cup {None}
          /\ phase \in {"idle", "reserved", "merging", "merged", "installing", "installed"}
          /\ revision \in [Tasks -> 0..1] /\ worker \in [Tasks -> Starters \cup {None}]
NoDuplicateMerge == mergeCount <= 1
OneWorkerPerGeneration == Cardinality(started) <= 1
InstallUsesReservedRevision == installed = None \/ revision[installed] = installedBasis
Spec == Init /\ [][Next]_vars
====
