The upgrade and settings tests could pass while consulting the machine running them.
The [verification instructions](../../Development.md#isolated-tests) give the supported boundary and its limits.

## Observation

Tests may contact only panes they start. The live store is read-only for delegated agents and reviewers.
An earlier incident report described an upgrade writing `AC_REPOSITORY` to real settings.
Commit `8dc76cd6` removed the insertion into the supplied settings file.
Neither that diff nor the current fixture establishes which process supplied a live path.
Attribution of that historical write remains unproven.

The initial investigation at `912ad931` ran the six workspace command tests matching `upgrade_test` and `settings::` with `HOME=/tmp/operator`, `PATH=/usr/bin:/bin`, private namespaces and `strace -f -e trace=%file,connect`.
All six passed.
The hypothesis that temporary stores and settings alone kept the tests independent of the operator was disconfirmed.

- The backup and retention test in [upgrade_test.rs](../../../crates/ac-cli/src/workspace/command_test/upgrade_test.rs) at lines 125–245 used a temporary settings file, fake systemctl and a fixture PATH.
  Its upgrade process still opened `/tmp/operator/.config/overlord/extensions.json` twice across releases and its `init --check` attempted `127.0.0.1:7378`.
  [upgrade.rs](../../../crates/ac-cli/src/workspace/upgrade.rs) line 263 also syncs the extension, whose [config lookup](../../../crates/ac-cli/src/workspace/extension.rs) at lines 14–25 defaults to HOME.
  [settings.rs](../../../crates/ac-cli/src/workspace/settings.rs) lines 319–346 also consult Tailscale and the configured peer service.
- The drift and seat-loop checks in [settings.rs](../../../crates/ac-cli/src/workspace/command_test/settings.rs) at lines 17 and 171 and the backup test selected the system Tailscale CLI outside the explicit fake cases.
  Its attempts to reach the daemon failed in the private namespace.
  The partial seat configuration in `init_check_ignores_a_machine_without_the_seat_loop` also read the default `worker-agents.json` through [seat_settings.rs](../../../crates/ac-cli/src/workspace/worker/seat_settings.rs) line 149.
  Running that test alone reproduced the named refusal under the private HOME.
  Its shared settings command now clears inherited variables.
- [The seat unit test](../../../crates/ac-cli/src/workspace/worker/seat_tests.rs) `an_ac_store_only_file_does_not_name_a_missing_store` consulted the same worker configuration.
  Running just this test produced the same refusal after one harness pass.
  It now supplies a successful agent configuration check and temporary store for both names while production retains the original lazy filesystem check.
  The extension sync and extension drift fixtures already selected their own registries.

## Detection and repair

The previous Make recipes inherited HOME, PATH, sockets and loopback.
Missing optional facts and refused connections did not invalidate the assertions about backups or settings.
The upgrade fixture now selects a temporary registry and a non-service port, and checks that need no Tailscale use a PATH without it.
The old suite under the launcher reported 266 passing tests and the launcher failed the command naming service port 7378.
The corrected six passed under isolation.

A temporary Rust test that ignored the result of running `ac --help` through PATH reported one pass inside the harness.
`make rust-test` failed with `Test isolation refused installed client ac`.
The planted test was removed.
The [retained probes](../../../tools/isolated/tests.rs) exercise descendants that ignore errors, unchanged decoy files, an uncontacted Unix listener, private sockets, missing tools and missing trace output.
The invariant is that a successful child cannot turn an observed forbidden access into a successful verification.

A synthetic store and settings path beneath the checkout exposed a gap in that invariant.
With a read-only checkout, a child could still print the decoy file before the trace caused the command to fail.
The launcher now checks operator paths against bind sources before spawning a child, resolving existing symlinks.
The retained overlap test requires a named refusal and checks that the child never printed its startup marker.

The legacy `bin/test_page_proofs.py` lines 120–144 used temporary HOME and stand-in commands.
Ceal's `scripts/ops/sign-blob.ts` lines 531–535 refused to run an offline test without namespace isolation, and `.github/workflows/linux-user-systemd.yml` lines 123–126 identified the host dependency.
The launcher combines those practices for the Rust, hook, observer and web test boundaries.
The product's upgrade behavior is unchanged.

## Further fixture findings

Running [the performance test](../../../crates/ac-cli/src/workspace/command_test/delivery_history.rs) alone produced one harness pass followed by a refusal for the default `repositories.json`.
Its offline `admin-show` now receives the same temporary repository map as its test server.

The [reply hook test](../../../crates/ac-cli/src/workspace/command_test/hook.rs) could lose its missing-route stimulus under tracing.
It deleted an entry that the [delivery tick](../../../crates/ac-cli/src/workspace/delivery/store.rs) republishes through [marker refresh](../../../crates/ac-cli/src/workspace/delivery/hook.rs).
Waiting for republication between deletion and the hook call reproduced the missing warning and the same unwrap failure.
The hook returned a denial because the route existed again.
The negative case now uses a private runtime directory with the marker and no routes, leaving the controller's copy intact.

The [report preview tests](../../../web/tests/report-preview.spec.ts) completed their assertions while leaving three fixture servers running.
Each surviving sandbox server had a temporary store with the preview test's report command.
The tracer followed all three after the harness exited.
Closing the server before pending page routes completed produced two failed queries in three trials.
Waiting for those handlers before closing the fixture let all three tests terminate successfully.
A forced error in `connect` after [fixture startup](../../../web/tests/comment-fixture.ts) left the server and temporary directory alive because the caller had no fixture to close yet.
The setup helper now closes on error. Repeating the forced error observed server exit and directory removal.
The launcher also fails and tears down the namespace if a test leaves processes behind for three seconds after its leader exits.

## Rule placement

A standalone Rust launcher can run before building the CLI.
Changing HOME and PATH alone would leave absolute paths and host services reachable.
A mount namespace alone would hide an ignored attempt from the verification result.

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| Select the platform and refuse test mounts that overlap operator state | Handwritten | Make dispatch and kernel namespaces must work before the product build. | Darwin dispatch, missing tool, mount overlap and private socket probes |
| Recognize operator paths, clients and endpoints | Handwritten | The translator lacks native path handling and parsing of strace records against host settings. | Ignored writes, executions and connections against decoys |
| Require zero status from both the leader and sandbox, a complete trace without refusals and timely shutdown | Handwritten | A model assuming exit reports and pipe closure cannot establish whether the OS delivered them. | Successful child, missing trace, unsuccessful child and leftover server |
| Select fixture resources and close them | Handwritten | These are filesystem, subprocess and browser handles. | Workspace commands and report preview |
| Run hosted suites directly | Handwritten | The workflow provisions disposable runners outside the CLI. | Rust and web jobs on pull requests |
