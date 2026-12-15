A full battery could hide a second battery that was charging, so Machines could omit the charging indication on AC power.

## Reproduction and cause

Running the [two-battery cases](../../../crates/ac-cli/src/workspace/worker/machines/facts/tests.rs) against the earlier readers returned `Some(false)` where both expected `Some(true)`.
The Linux loop in [facts.rs](../../../crates/ac-cli/src/workspace/worker/machines/facts.rs) overwrote the result on each known status, while the macOS parser stopped at the first internal battery.
Both reduced a host to a single battery without specifying how to combine observations.
Single-battery fixtures could never distinguish those implementations from a correct reduction.

## Detection and scope

The [host facts contract](<../../../crates/ac-cli/src/workspace/worker/Worker Contract.md#host-facts>) now defines how to combine observations.
Both readers feed the same accumulator after excluding peripherals.
The regression tests exchange the statuses between two batteries and check both macOS line orders.
Linux directory order remains unspecified.
The Linux power source already accumulates online and discharging observations independently, and the macOS source comes from the header.
Neither needs the battery status reduction.

Independent review called for checking the persisted reading as well as the parser.
The [restart test](../../../crates/ac-cli/src/workspace/command_test/machine_facts.rs) compares the full team reading across a restart, including its observation time.
With the hardware input temporarily set to a charged internal battery followed by a charging one on AC, the isolated server test reported a portable server with charging true and preserved that reading across restart.
A parser fixture cannot establish what a live Mac reports.
