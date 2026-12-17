A daily retrospective can make the [workspace](<../../../crates/ac-cli/src/workspace/Workspace Contract.md>) outage test count two controller comments when only one outage was announced.
The failing CI assertion ran eight seconds after the default daily boundary and reported `left: 2`, `right: 1`.
The preceding `outages_told == 1` check passed.
CI did not print comment IDs, so the identity of its second comment remains unknown.

## Cause and reproduction

The [clock](../../../crates/ac-cli/src/workspace/server/clock.rs) can wake on a store revision, even during the normal idle interval.
Both [outage announcements](../../../crates/ac-cli/src/workspace/duty/mod.rs) and [daily retrospectives](../../../crates/ac-cli/src/workspace/retro.rs) use the controller identity.
The [test reader](../../../crates/ac-cli/src/workspace/command_test/duty.rs) used authorship alone as evidence of an outage post.
It must retain any unexpected additional announcement, even one with a malformed key.

A temporary probe in `silence_past_the_limit_is_told_once_per_outage_and_brief_silence_never` used the [retro fixture](../../../crates/ac-cli/src/workspace/command_test/retro.rs) after recording the second outage with its key already occupied.
It set the daily time to midnight, backdated installation by two days, restarted the server and waited for the retro.
The isolated `cargo xtask rust-test --test workspace-command silence_past_the_limit -- --nocapture` run used a private home and guarded executable path.
The observed IDs were the first outage key and the recorded retro body key.
The original assertion failed with two posts and the repaired assertion passed with one.
Copying the first announcement under an unexpected third key made the repaired assertion fail with two again.

## Detection boundary

The retro transaction records the retrospective and its body together.
These fresh stores span at most one daily boundary, so the reader can exclude exactly the latest recorded retro body from the same snapshot.
The shared reader covers both duty and [reporter retirement](../../../crates/ac-cli/src/workspace/command_test/reporter_end.rs).
The existing delivery checks still inspect the actual destination, body and occurrence state.
The separate retro test checks the producer.
No production schedule, delivery rule or persistent fixture changed.
