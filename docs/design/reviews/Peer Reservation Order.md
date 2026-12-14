The [peer retirement test](../../../crates/ac-cli/src/workspace/command_test/peer_retire.rs) rejected two correctly registered workers in reverse order during [verification](https://github.com/spilist/agent-company/actions/runs/49234472171).
The test must check both identities and their states even when reservations share a timestamp.
The [worker contract](<../../../crates/ac-cli/src/workspace/worker/Worker Contract.md>) describes how peers reserve and retire workers.

## Diagnosis

At integration revision `9294072d`, the [reservation writer](../../../crates/ac-cli/src/workspace/worker/machines/host.rs) at line 302 used SQLite whole seconds.
The [test ledger](../../../crates/ac-cli/src/workspace/command_test/peer_start.rs) at line 126 broke ties by name.
Inserting the two names with equal times returned the second worker first, reproducing the failed comparison at line 84.
The log showed both expected names and states, ruling out a missing registration, but did not record timestamps.

## Detection and repair

The assertion assumed that query order preserved insertion order, so runs crossing a second boundary could hide the defect.
The release check made the same assumption.
Both checks now sort the actual and expected pairs, preserving multiplicity and requiring that only the first worker finishes.
A swapped state after release must still fail.
The other ledger callers check membership, counts or all states, and the tick checks already select workers by name.
The shared query and production scheduling stay unchanged.
Independent review focused on whether the comparison could hide a missing worker or release of the wrong one.
