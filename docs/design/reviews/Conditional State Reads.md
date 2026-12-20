The [compression test](../../../crates/ac-cli/src/workspace/command_test/decisions.rs) compared responses across a real change in the workspace.
Under the [workspace contract](<../../../crates/ac-cli/src/workspace/Workspace Contract.md>), an unchanged view must keep its identity tag across gzip and zstd and answer that tag with an empty 304.

## Reproduction

Run the workspace-command test filtered to `a_compressed_state` with a temporary home and a system-only search path.
For diagnosis, pause the test client before its first gzip GET while the server continues through a delivery pass.
Compare the SQLite header change counter and receiver rows on either side, then request identity and gzip with and without the original tag.

The narrow baseline passed without the pause.
With the pause, the first unconfigured receiver appeared and the counter advanced from 8 to 9.
Both encodings returned 200 with the same new tag, including when sent the old tag.
The identity body showed changed delivery state.
This reproduces both failure signatures without establishing which writes occurred in past runs.

Across the same pause with the writer reserved, the counter stayed at 8 and the receiver table stayed empty.
Both encodings kept the original tag and returned 304 for it.
The idle offer, journal and stats still differed between identity bodies as time passed.
The test compares validators and wire formats without assuming byte-identical snapshots.

## Cause and coverage

- [Delivery](../../../crates/ac-cli/src/workspace/delivery/store.rs) calls the [receiver recorder](../../../crates/ac-cli/src/workspace/delivery/store/observation.rs) at line 470 even without a configured host.
  Its first observation writes a row at line 31.
- [Tag construction](../../../crates/ac-cli/src/workspace/store.rs) includes the revision at lines 464–469.
  The [handler](../../../crates/ac-cli/src/workspace/server/state.rs) compares the tag at lines 42–44 before compression.
- The verifier failed at the right comparison but lacked a stable input.
  The [fixture](../../../crates/ac-cli/src/workspace/command_test/serve.rs) now reserves the SQLite writer after setup so HTTP readers can compare views at one revision.
  Two design reviewers called for checking the original validator across the delivery pass.
- An earlier fix, from a loaded run that showed the receiver appearing between requests, waited for that one receiver row before comparing.
  The hold replaces that wait because it also keeps every other journal writer out of the comparison.

| Surface | Detection gap | Prevention |
|---|---|---|
| Compression, decisions.rs:140–185 | A quick run could miss the receiver write | Hold the revision from the identity GET through both encoded conditional GETs |
| [First read](../../../crates/ac-cli/src/workspace/command_test/first_read.rs), lines 48–154 | Five attempts could hide a failed comparison | Hold across views and sessions and check the first tag once |
| [Invalidation](../../../crates/ac-cli/src/workspace/command_test/idle.rs), lines 119–196 | A constant validator could pass an unchanged pair | Keep real comment and reading writes, plus clock and file changes under the same revision hold |

The lock leaves time, external files and pane observations live.
Tests of changing panes and terminal openings intentionally exercise those changes.

## Pickup holds

The [pickup test](../../../crates/ac-cli/src/workspace/command_test/idle_offer_test.rs) received 200 while checking an unchanged tag for 304.
An independent SQLite connection committing a probe row between the two reads reproduced that result before any slot operation.
The original run did not identify the writer.
A journal change after the baseline can also make the next 200 pass even if the server misses the external change.

The test now calls the same revision hold after setup and before its first baseline.
With a zero busy timeout the probe writer returned `SQLITE_BUSY` in all four comparisons.
Each baseline returned 304, and claiming a slot with a peer reservation, rewriting the worker record, finishing the reservation and releasing the slot each produced 200.
The probe was temporary.
The slot files and peer ledger stay writable throughout the comparison.

## Device counts during dispatch

The pickup test again received 200 at an unchanged comparison on a run with the journal reserved.
That run recorded only the status, so which input changed then is unknown.
A journal reservation leaves the notification registry independent.
A change in its readability can both fail a 304 check and hide a missed change behind an expected 200.

A temporary probe let the real [dispatcher](../../../crates/ac-cli/src/workspace/push/dispatch.rs#tick) list devices between requests while a second connection held a registry read.
Even with both cutoff columns present, [opening the registry](../../../crates/ac-cli/src/workspace/push/devices.rs#open) used an immediate transaction whose commit needed an exclusive lock.
The [board count](../../../crates/ac-cli/src/workspace/push/devices.rs#counts_readonly) encountered SQLite busy while preparing its query.
Of ten [tag inputs](../../../crates/ac-cli/src/workspace/store/snapshot.rs#tag), only the device counts changed, from two zeros to unknown at journal revision 10.
The server returned 200 with a null device count, then answered the original tag with 304 after the reader released its lock.

Checking all seven required columns (`id`, `route`, `endpoint`, `decisions`, `comments`, `decision_after`, `comment_after`) with a read-only schema probe before taking a write transaction let dispatch and settings reads finish with the reader still open.
Only a missing table or missing legacy cutoff columns fall back to the existing `IMMEDIATE` migration with its in-lock recheck; busy, corrupt and permission probe errors return without a second busy window.
Zero-timeout [registry reads](../../../crates/ac-cli/src/workspace/push/devices.rs#readonly_state) return aggregate counts plus a canonical `ORDER BY id` fingerprint over all seven columns from one connection, or unknown on any probe/read error; an absent file stays zero and an empty table has the same empty fingerprint.
[Observation and tag](../../../crates/ac-cli/src/workspace/store/snapshot.rs#tag) consume that one read, so route, endpoint, preference and cutoff changes with equal aggregate counts still invalidate the state tag while unreadable registries remain unknown.
The [registry test](../../../crates/ac-cli/src/workspace/push/devices/tests.rs#dispatch_can_list_devices_while_the_board_counts_them) keeps a reader open while listing and getting a registered device; [units](../../../crates/ac-cli/src/workspace/push/devices/tests.rs) cover legacy concurrent migration, missing required columns, fingerprint changes, zero-byte/corrupt files and the single busy window.
The [HTTP test](../../../crates/ac-cli/src/workspace/command_test/device_read.rs) keeps the journal fixed while a real settings GET overlaps conditional state, and a [real PUT/GET route switch](../../../crates/ac-cli/src/workspace/command_test/device_read.rs) with equal counts changes the tag.
