The [worker contract](<../../../crates/ac-cli/src/workspace/worker/Worker Contract.md>) keeps account identities out of weekly reports.
The [Google weekly check](../../../crates/ac-cli/src/workspace/worker/usage/google_tests.rs) rejected a public row because its serialized JSON contained the first four digits of a synthetic account identifier.
The failed run did not retain the exact timestamp.

## Reproduction and correction

Holding the sample time at 1797813708172 reproduced the rejection.
The [weekly query](../../../crates/ac-cli/src/workspace/worker/usage.rs) joins accounts internally and selects the public number.
Only the numeric start and observation times contained those digits.
Scanning the entire serialized row confused public time with private identity and could also miss an identifier with a different prefix.

The test now compares the entire projected row at that same time, including account number 1 and 30 percent used.
An extra account field or an identifier substituted for the number fails equality.
The duplicate-window case still expects no rows.
This covers the weekly projection only. The separate battery fixture checks a fixed identifier in a controlled sample with no live clock.
No second matching account check was found in worker tests.
