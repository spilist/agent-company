A seat can open for a [ready task](<../Worker Sessions.md>) that another owner takes and reports before the seat registers or assigns it.
The expected task revision and generation survive a report, so they do not fence that transition.
A command-boundary regression first showed the old assignment succeeding after the report and changing the route.
The first attempt at that regression rejected an unknown field at parsing, so it was not evidence of the race; removing that field exposed the successful stale assignment.

The invariant is that an ordinary automatic seat assignment commits only while the task is ready.
The assignment transaction checks that condition before revising or routing.
The start record identifies automatic seats across retries.
Missing or malformed flags keep the readiness check, except for a legacy restart with its report and trigger.
Registration uses one snapshot of the ledger schema and row.
Older ledgers recorded only confirmed starts.
Read errors hold registration while already registered workers can still exit and release slots.
Omitting the condition on manual and restart assignments preserves their stored request bytes across upgrades.
The existing exact report repair and manual assignment remain separate.
Before registration, a clean seat with a consistently identified other owner and reported task can use the existing lost-seat cleanup.
Dirty, ambiguous and already registered seats are retained.

Producer evidence is the automatic start flag on the assignment request.
Consumer evidence is the transaction's phase check and command regression comparing the report and route.
Isolated process tests cover reports before registration and after partial registration, including a legacy record without a ledger; receipt replay and exact-report repair tests cover permitted paths.
The model explores registration before and after the other owner's report.
These observations do not establish behavior of inaccessible or corrupted external stores.

The detection gap was a test that exercised a running competing owner but did not advance that owner to reported, plus a generation fence that report deliberately does not advance.
The smallest detection is a report inserted between reading the assignment basis and submitting it.
Sibling review: manual assignment intentionally retains its existing semantics; exact repair retains its report and trigger fence; remote peer reservation uses its own transaction and was not changed; ambiguous or dirty seat cleanup remains conservative.
Remote automatic assignment also sends the condition; its reserved basis additionally fences an intervening take.
