The [worker contract](<../../../crates/ac-cli/src/workspace/worker/Worker Contract.md>) relies on identifying the signed-in account.
The [account fixture](../../../crates/ac-agents/src/account/agy.rs) must deliver a simulated login status to the account reader before the test can check identity and redaction.

## Failed launch

At 7f196496 the account test sometimes reported “Cannot read the CLI account configuration” at line 188.
The reader maps a failed spawn and unreadable output to the same public error to avoid exposing CLI data.
Tracing only executable launches while repeating the three account tests reproduced the failure on iteration 15.
The kernel returned ETXTBSY for the generated executable before it could print a status.
The trace established a busy executable but did not identify which process still held a writable descriptor.

## Boundary

The fixture now runs the existing shell with the production arguments.
The shell reads the file named by the first argument in the temporary home and the script checks the remaining status flag.
Only input files change between cases.
The production reader, timeout and public error are unchanged.

Forty traced repetitions passed with the shell as the executable, and the account suite passed all 39 tests.
The test still checks the selected home, storage setting, account mismatch and redaction.
The [worker command fixture](../../../crates/ac-cli/src/workspace/command_test/machine_facts.rs) separately exercises discovery by executable name.
Neither fixture establishes that a deployed host has a valid login.

The [account attribution review](<Agy Account Attribution.md>) records the quota collector two-status boundary and cost.
