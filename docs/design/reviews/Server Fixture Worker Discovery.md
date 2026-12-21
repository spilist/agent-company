The workspace command server must discover only the workers a test supplies.
A host login check used to create a decision that displaced the second request in the reminder test.

## Diagnosis

At 2889f5e5 the [reminder test](../../../crates/ac-cli/src/workspace/command_test/nudge.rs) chose the first other thread at lines 66–74 and failed at line 82 with `assertion failed: text.contains(&second)`.
The [login watcher](../../../crates/ac-cli/src/workspace/server/login.rs) opened a decision on a fresh login-required reading at line 89.
The [account probe](../../../crates/ac-agents/src/account/agy.rs) ran the discovered executable with `login --status` at line 63.
The [server fixture](../../../crates/ac-cli/src/workspace/command_test/serve.rs) replaced home at line 188 but still inherited executable lookup in the default and landing cases.

With the shell fallback disabled, the same test binary passed with just system utilities on its search path.
Prepending a directory with a fake agy that recorded arguments and exited 1 recorded one login probe and reproduced the same failure.
This distinguished discovery from a reminder timing failure.
Selecting a thread by request ID alone would have concealed the unexpected probe.

## Detection and scope

The old test could pass on a clean builder because it never sampled a host worker.
Restoring the parent path immediately before spawn now trips the fixture directory assertion even without a worker installed.
The assertion checks the configured directories and the reminder test checks actual delivery.
These are process boundaries outside the generated reading freshness rule.

Default, managed and built-in landing servers share the same utility directory.
Discovery and configured workers retain their supplied executables.
Independent review identified a second lookup path through the login shell in the [profile fixture](../../../crates/ac-cli/src/workspace/command_test/codex_profile.rs).
Its profile now sets the full search path, and the [binding test](../../../crates/ac-cli/src/workspace/command_test/codex_paths_test.rs) still checks the path captured before entering the pane.
The [worker contract](<../../../crates/ac-cli/src/workspace/worker/Worker Contract.md>) still governs real discovery and login recognition.
This covers the shared server fixture, without claiming isolation of every standalone CLI invocation.
