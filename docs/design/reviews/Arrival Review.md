The [managed queue](../../Landing.md#automatic-queue-handoff) previously had no enforced independent review before publication.
A worker could compile against an old caller and break a caller added on main.
A second review of the branch alone still misses that failure.

## Detection

Three synthetic integrations exposed a changed function signature with a new caller on main, a completion marker written before a failed post and a filter that omitted top-level files.
A read-only Claude run on each merged checkout returned a block using the [arrival question](../../../crates/ac-cli/src/workspace/landing/arrival.rs).
The compiler independently reported E0061 for the merged caller.
These are individual observations. They establish neither a return rate nor live coverage of all providers.

A check for no pull request alone missed a queue turn consumed before returning a blocker.
With the early blocker path disabled and the final publication guard intact, the [process test](../../../crates/ac-cli/src/workspace/command_test/serial_queue/arrival.rs) observed one attempt instead of zero.
It starts with no fetched main, a caller absent from the worker branch and a first provider that exits unsuccessfully.
The second provider must see the caller and return a blocker. The worker must receive one repair request with no publication attempt.
The publication guard independently rejects a result for a different base, report or head.

## Progress

Two reports with missing commits could take both preparation slots on each ordered scan.
Releasing a failed slot without remembering the failure admits the same report again ahead of later arrivals.
The permit test fills both slots, fails both preparations and requires the next two reports to get the slots while the first two wait.
The provider timeout uses the existing [process group test](../../../crates/ac-cli/src/workspace/landing/tests.rs).
A provider that detaches its own daemon falls outside that guarantee. Approved adapters must run in the foreground.
The [operator contract](../../../crates/ac-cli/src/workspace/landing/Provider.md#arrival-review-for-the-managed-ac-queue) defines the failure and retry behavior.
