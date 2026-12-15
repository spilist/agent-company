A delayed [daily retro](../../../web/Workspace.md#daily-retro) could lose the first observation of a PR problem.
An on-time retro could repeat an observation from the previous one.

## Reproduction and cause

With the previous retro ending at second 34, a comment at second 35 disappeared when the next window began at second 44.
Moving that start back to second 34 recovered the comment but also repeated one posted before the previous body in second 34.
Both failures reproduced with the original SQLite projection in slot scratch with a temporary scratch home and a search path of `/usr/bin:/bin`.
These synthetic cases establish the failure mechanism only.

In [retro.rs](../../../crates/ac-cli/src/workspace/retro.rs), `due` measures back from the current tick, so consecutive windows can have gaps.
The inclusive second comparison in `in_window` cannot distinguish comments on opposite sides of a post within a second.
The first task and cause pair survived deduplication, but its timestamp could still select zero or two retros.

## Prevention and scope

The body posted by `tick` commits with the retro record.
After the initial time window, [friction history](../../../crates/ac-cli/src/workspace/retro/friction.rs) uses that body’s sequence to select each new task and cause pair once.
A new task can bring the group back with its original source IDs.
The other sections describe a time window or current state and retain their existing bounds.
Manual and automated publication share this intake, so neither needs a separate cursor.

The [controller test](../../../crates/ac-cli/src/workspace/command_test/retro.rs) previously checked only one body with friction.
Run `cargo xtask rust-test --test workspace-command retro::` to exercise three bodies across restarts.
The original second body lacked both new observations.
The repaired second body includes both and the third has no group for a retry alone.
Review ordering and the public prompt separately because the controller test cannot establish what leaves the workspace.
