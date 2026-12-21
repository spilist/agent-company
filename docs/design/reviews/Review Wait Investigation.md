A completed external review can wait for main while the [serial queue](../../Landing.md#automatic-queue-handoff) checks an independent report.
Previously the supervisor classified this wait as a review in flight and kept the same publisher on every pass.

## Evidence at the boundary

The isolated workspace test starts the supervisor with a local Git origin and a GitHub process double.
It restarts after each of two PR submissions and again after the second report reaches repair.
The first report keeps the lane through running Verify, then yields when two matching external review reads show a complete discussion and no main decision.
The second report reaches Verify and receives a repair comment after main blocks it.

A failed lookup and an empty lookup on the parked integration produce no new publication.
After the discussion changes, the earlier pass cannot authorize a merge.
A fresh pass leads to one merge request for the original head with both the checkout hold and database fence present.
The test counts two Git pushes and two PR creation requests in total.
These are process observations against fixtures and do not establish what happened in the live incident.

## Recovery limit

The supervisor records the report, base and integration head before publication.
A legacy publisher without that binding may already have produced an external effect.
It stays held for reconciliation because the live PR base cannot establish the original tested base after main has moved.

## Withdrawal during verification

The restart check originally kept both reports current.
Withdrawing the first report during Verify instead left the next publication waiting for reconciliation after restart.
The publisher had observed the PR but saved only the intent to publish.
An exact open PR on the bound base now confirms that binding before verification.
A current report still owns the lane during Verify.
A withdrawn one can leave selection after confirmation, subject to the existing merge and installation fences.
An unknown creation outcome still needs reconciliation.

## Main moving past a bound publication

The arrival review of the queued report found a permanent stall.
A confirmed publication rebuilt its integration on the bound base after main had moved, and the PR's moved base then failed every pass without giving up the lane.
The restart check now pushes a new main and moves the PR base while the first report's Verify runs.
It previously held with "Integration no longer matches this report and base".
Now the first report keeps the lane until that run finishes, since a run of the old integration still costs CI even though it can never be merged.
The independent report then publishes on the new main and reaches Verify and repair, and the first report is integrated again with a new binding on the new main.
The check counts three pushes and no merge request or hold.
A publisher yields when local Git shows main descends from its bound base, the exact PR is still open and its latest Verify run has completed.
Before any push or PR creation on the old base it stops without an effect.
An unknown creation outcome or an unreadable run keeps the lane.
A confirmed PR missing from the listing keeps the lane and names the report for reconciliation, and a main that does not descend from the bound base, before or during publication, waits for reconciliation.
