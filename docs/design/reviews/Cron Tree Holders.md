An older process could hide a live worker sharing its checkout and allow another [cron wake](<../Cron Wake.md>) to resume the same work.

## Detection gap

The single-holder fixtures supplied a start tick directly to [busy](../../../crates/ac-cli/src/workspace/worker/cron_recovery.rs#busy).
They bypassed the Linux scan, where the earliest tick established that at least one holder predated the wake.
Excluding the slot from the live count required every observed holder on that boot to predate it.
The generated quiet decision consumed the resulting count correctly but could not recover the missing information.

## Evidence

The mixed case in [subprocess_helper](../../../crates/ac-cli/src/workspace/worker/cron_recovery_tests.rs#subprocess_helper) keeps two processes in a reused tree and sets the recorded start equal to the second process's tick.
Before the repair, recovery returned zero live and zero unknown with the slot marked unrelated.
Taking the latest tick in the same pass produced one live and zero unknown and prevented a quiet result.
Settlement also returned live, then unrelated after the newer process exited, then released after both exited.
Both paths use the same classification.

The two design reviews called for distinct ticks and a direct check of the live count to exclude an observation error.
The scan remains a non-atomic observation of same-user working directories.
It cannot identify descendants that leave the tree and escape the group and inherited lock.
A different boot still rules out descent from the recorded wake, and observation errors still leave ownership uncertain.
