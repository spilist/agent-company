The [worker contract](<../../../crates/ac-cli/src/workspace/worker/Worker Contract.md#automatic-rotation>) requires positive usage and a matching local login at selection.
A saved skip must never enable a different account.

## Review and reproduction

Two independent design reviewers blocked the proposal on first-use prerequisites, timed recovery, lock ordering and login binding.
The revision retains the Overlord observer prerequisite, uses the existing cursor transaction and checks Muse against the worker's own local profile.
Two independent shipment reviewers blocked full acceptance of `2fc0efb0`.
The consumer review found a Claude folder-trust stop, a missing timer observation and inaccurate allowlist guidance.
The state review identified three hypotheses, each reproduced in a disposable controller with a simulated quota feed.

- A positive Google window with a string reset of `"1"` created a worker window.
  The reset parser in `worker/rotation.rs` lost the distinction between an absent value and a failed integer conversion.
  The revised parser rejects malformed and overflowing timestamps before selection.
  Repeating the same input produced no window.
- Skipping enabled account A, removing the file, clearing skip and installing disabled B for that CLI left B enabled.
  `worker/seat_skip.rs` saved only a CLI name and kept it after the file disappeared.
  The restore key now includes file, CLI and account, and discovery clears obsolete restore state.
  Repeating the sequence left B disabled.
- A skip committed while selection waited on the cursor still allowed a window.
  `worker/rotation.rs` read the journal before the cursor transaction, even though it reread the file inside it.
  Both are now read after acquiring the lock.
  Repeating the sequence created no window.
  The snapshot can still change after it is read, as the existing [rotation model](../../../crates/ac-cli/src/journal/spec/Rotation.tla) allows.

## Evidence boundaries

The translated rules cover eligibility, time bounds, skip and rotation.
Their samples receive decoded inputs and cannot detect a malformed provider response, a file replacement or a journal read occurring too early.
The Rust tests exercise provider decoding, replacement, cursor sharing and the child process arguments.
The same selector covers unnamed hand starts, retries and seat starts.
An explicit named start intentionally bypasses it.
In a separate run the cursor remained writable during a delayed usage command, exhaustion prevented a claim and a later positive feed allowed an automatic retry.
Changing the login before entry then produced a refusal without an entered mark or child.

The real Muse and Codex clients reported in a disposable workspace using a minimal pickup script.
Codex needed a hook choice, and Claude stopped at a trust decision for the disposable repository.
Those observations do not prove unattended startup on a new machine.
A second Claude trial used a disposable worktree of the already trusted repository, isolated tmux, a local daemon with a fresh Claude cache entry, and the release controller with other CLIs skipped.
The first script misread the backticks around the endpoint.
With the corrected script in a fresh fixture, Claude took the task, posted `probe-intro` and `probe-plan`, and reported without pane input or a new trust grant.
The OpenCode and agy checks used stand-in executables.
The commander's installation owner can confirm the remaining real pickups on trusted machines with those CLIs, logins and observers.

## Separate Go profiles

The [external review](https://github.com/spilist/agent-company/pull/228) found that a valid OpenCode login could disappear from rotation.
At `c02d606`, `quota_collect/go.rs` lines 6–14 chose one key, preferring Pi.
The scalar collector fed only that identity to `quota_collect/mod.rs` line 194.
The exact match at `worker/rotation.rs` lines 152–161 therefore had no observation for a different OpenCode login.
The seat fixture in `seat_discovery.rs` lines 65–67 supplied a matching quota directly and could never detect the omission.
With synthetic Pi at zero and OpenCode at 85% remaining, the old daemon emitted only Pi and the enabled seat went into cooldown without a window.

The [boundary test](../../../crates/ac-cli/src/workspace/command_test/go_profiles.rs) runs the actual daemon with a temporary HOME and a fixture-only PATH containing a synthetic usage transport.
It forces a refresh by resetting only the cache timestamp between runs.
The old daemon fails the two-ID assertion.
The repaired collector publishes both IDs, and its unit test counts one call for shared keys and two for distinct keys.
With positive Pi and exhausted OpenCode the unnamed starter reports one exhausted worker.
When OpenCode fails after success, its old windows survive with an error and the starter refuses them.
After recovery, exhausted Pi and positive OpenCode reach worker entry through the seat loop.
The agent observer, provider responses and OpenCode executable are simulated.
The [native observer qualification](<Native Worker Observations.md>) covers the later daemon changes.
The repository now runs this test under `make worker-observers` with the same placeholder assets used by Rust CI.
To run just the Go boundary test from a clean checkout, use the following commands.

```sh
mkdir -p vendor/overlord/web/dist/assets
touch vendor/overlord/web/dist/index.html
cargo build --locked --manifest-path vendor/overlord/Cargo.toml
AC_TEST_OVERLORD="$PWD/vendor/overlord/target/debug/overlord" cargo test --locked --test workspace-command distinct_go_profiles -- --ignored
```

The two independent design critiques agreed on deduplication at the provider boundary and asked for the reversed balances and warm error sequence above.
The cache already matches retained windows by ID.
The other built-in providers have one active profile per worker, and Muse intentionally probes its own profile.
Named starts intentionally bypass quota selection.
The existing account limit remains a constraint for installations with many quota extensions.

## Restart fixtures and timing

Five repair tests on the earlier PR head waited for a worker window on CI.
The built-in landing fixture in `command_test/serve.rs` line 156 excluded its own executable directory from stand-in setup.
With a temporary HOME and only system tools on PATH, the restart reported zero exhausted and zero unknown because the matching login had no executable.
Adding just the missing executable to the running fixture let the same restart finish.
The fixture now supplies its stand-in alongside its Git and review tools.

A release probe timed `seat::tick` directly on a disposable enabled controller with three slots and one already taken task.
It checked the two-second return interval and `no_work` after each call outside the measured section.
The first tick including due work took 1.021 s.
The next 100 averaged 12.91 ms with an 11.17 ms median and 20.19 ms 95th percentile.
A separate release run of `measure_worker_discovery` measured 791 ms for one due check including live Muse usage, 130 ns per warm timer check, 20.06 ms per local quota and capability pair and 3.49 ms per pass over all five profiles.
These wall times exclude the two-second sleep and background provider refresh.
The idle fixture does not measure a full production journal or worker launch.
