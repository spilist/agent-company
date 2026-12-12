One Overlord daemon observes the five [worker CLIs](<../../../crates/ac-cli/src/workspace/worker/Worker Contract.md#automatic-rotation>) without installing an observer per CLI.
The seat loop still requires a matching, current balance.
[Overlord 35](https://github.com/corca-ai/overlord/pull/35) separates Go profiles.
[Overlord 36](https://github.com/corca-ai/overlord/pull/36) adds native Muse and OpenCode observations and Muse quota collection.

## Installed source and upgrade

The running executable, the service executable and the retained release build all had SHA-256 `6611e7c24071c6d5bd2993258f10066816bbb8d54e21e715aecf499e5ac85852`.
The retained checkout was clean on `install-vkb` at `93c6f7664e7409620413755fdba4f762fbb90362`.
This identifies the artifact independently of the current upstream branch or the vendored base.
The service deploys a separate executable and ac's upgrade never replaces it.
Record the release revision and binary digest together at deployment and check the running executable again after restart.

For the installation owner, the following sequence preserves the deployment branch's board, keyboard and guarded input changes.
Use a clean build checkout of the retained revision and set `AC_TREE` to the ac checkout with this change.
The patch includes the native observers and the fork's draft checks.
Apply the Go change once first.
The upstream observer PR does not contain the fork's input box.

```sh
git switch -c native-workers 93c6f7664e7409620413755fdba4f762fbb90362
git fetch https://github.com/corca-ai/overlord.git refs/pull/35/head
git cherry-pick 9bc377275bb65f6a73a970890b1a6f844d5f6d3b
git -C "$AC_TREE" diff -U1 1cb8e9af HEAD -- vendor/overlord/src | git apply -p3
npm ci && npm run build && cargo build --locked --release
cargo clippy --all-targets -- -D warnings && cargo test --locked
```

Pin the ac side of the diff to this change if later commits touch the vendor tree.
Compare the resulting source before deploying.
The combined release built with the actual frontend assets and passed the fork's Rust tests on Linux with a non-hidden temporary directory.
A hidden parent in the system temporary path causes two unrelated hidden-file fixtures to fail.

Keep the old binary for rollback, replace the service executable atomically and restart the Overlord user service with the existing settings.
Verify the running digest, then check `/api/capabilities` for a single enabled built-in entry each for `muse`, `opencode` and `muse-quota`.
Before upgrading ac, check the local quota feed and session identities.
After upgrading, inspect `ac worker list` in the service environment before enabling seats.
Old manifests can remain for rollback.
Restore the two previous binaries together if a required worker loses observation.

## Measurements and limits

An isolated tmux server hosted one process named Muse holding a synthetic registry entry and session lock.
Each release received one sessions request per second for 60 seconds.
The test appended eight alternating accepted and terminal events at seven-second intervals beginning just after the fourth request.
Latency runs from append to the first changed API response.
CPU is the sum of Linux user and system ticks for the daemon and its reaped children at 100 ticks per second.
Separate exec traces counted observer children, excluding shared pane enumeration, the initial bell hook and the test socket wrapper.

| One pane | Observer processes per minute | CPU seconds per minute | Median change latency | Maximum |
|---|---|---|---|---|
| Installed extension | 10 shells, 10 Python, 5 extra tmux | 1.49 | 2.926 s | 5.850 s |
| Native | 0 | 1.14 | 0.876 s | 0.886 s |

Both runs observed all eight transitions.
A separate 61-second run with changes synchronized to the old polling interval gave 4.94 s and 0.88 s medians.
Latency depends on poll phase and the client's own request interval.
Neither experiment measures fleet load or a dashboard with no readers.
The native trace included enabled legacy manifests, reload and a cold quota refresh.
The observer started no helper and the old quota command never ran.
The distinct usage probe remains on the daemon's demand-driven refresh path.
With synthetic balances and a cache aged 300 seconds no probe ran.
At 601 seconds one probe returned both allowances and 32 additional extension accounts left the local result capped at 32 with Muse present.

## Failure and recovery evidence

The process fixture initially passed while the real Muse Code 1.4.28 TUI appeared as a shell.
The launcher replaces itself with a versioned executable.
After classification was fixed, the real session still had no identity because two descriptors referred to the same lock and the adapter counted descriptors.
The invariant is one distinct lock directory matching the session registered to that PID.
The [classifier](../../../vendor/overlord/src/procs.rs) and [session reader](../../../vendor/overlord/src/file_state/muse.rs) now exercise the versioned name and repeated path.
OpenCode's file check likewise permits duplicate handles to the same database.
The other existing observers retain their own file formats and tracking rules.

In a temporary HOME with the real Muse echo provider the combined daemon returned an exact session and turn timestamps.
Guarded input returned 409 for the wrong session and for an unsent draft, then 200 at the empty prompt.
The OpenCode stand-in opened an integer-timestamp v2 database inside a real tmux pane.
An old row gave no identity, a fresh row produced working and then idle, and a second pane in that directory removed the match.
A fixture with SQLite REAL timestamps also gave no identity.
Real OpenCode and agy pickup and runtime behavior on macOS remain unverified.

Run `make worker-observers` for the native tests and the daemon-to-seat checks.
They exercise independent Go balances, Muse failure after success, profile replacement and recovery.
The provider commands and worker processes there are fixtures.
The earlier [worker discovery trials](<Worker Discovery.md>) covered real Codex, Claude and Muse pickup on the preceding implementation.

## Guarded input regression

Independent review of the first candidate identified an untested draft.
The Muse adapter treated the words of a known hint as evidence of an empty input when the cursor was at the start.
If a user typed the same words and moved back to the start, guarded input had to wait.
The disconfirming test was a real Muse echo session on a disposable tmux socket with temporary HOME and PATH limited to the system tools.
Typing `Type @ to search and insert workspace file paths` and pressing Ctrl+A produced a bright row and cursor column 2.
The guarded keys request returned 200 and joined an unsent draft.

The safe invariant is that matching words never establish an empty composer.
The [input check](../../../vendor/overlord/src/file_state/input_box.rs) at line 25 now shares the existing prompt, cursor and dim attribute checks with Codex and Claude.
Replaying the same session steps returned 409 for the matching text, 409 for another draft and 200 for an empty prompt.
A bright placeholder can delay delivery.
The [regression test](../../../vendor/overlord/src/file_state/input_box.rs) at line 51 replaces a positive bright-hint assertion with paired bright and dim cases.
The earlier unrelated draft and cursor movement tests missed this collision.
The daemon rechecks the screen on guarded input, so the consumer exercises the same rule as session observation.
OpenCode, Pi and agy lack this composer signal and remain outside this check.
The review concerns the deployment fork. Upstream has no equivalent guarded input path.

## Worker lifecycle fixture

The isolated worker lifecycle test twice returned `left_work` where it expected a pane change before close.
The intended sequence is a matching shell at first read, no pane at recheck and no close request.
The server and worker pass shared one scripted session feed.
In a diagnostic run, three seconds without starting the pass advanced its read counter from 37 to 43 and consumed the transition.
The [stand-in](../../../crates/ac-cli/src/workspace/command_test/delivery.rs) at line 108 advances on any watcher request.
The delivery poller therefore let the pass see an absent pane on its first read.
Ordinary stable fixtures tolerate repeated reads.
Only the [worker close test](../../../crates/ac-cli/src/workspace/command_test/worker.rs) at line 365 scripts a one-read transition.
The previous null check also accepted an unrelated error.
The repaired fixture gives this pass an exclusive listener and checks for two observations, the specific changed-pane refusal and zero successful input requests.
This changes no product behavior.
