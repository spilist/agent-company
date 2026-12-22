---
profile: design
---

Verification reports elapsed time so developers can find repeated work and slow phases.
Developers and CI need the same checks with less repeated work and visible costs, as described in [development](../Development.md).

The [timing review](<reviews/Verification Timings.md>) records the measured costs and the limits of the comparisons.

## Existing practice

The legacy runtime's `bin/orch-web-build.sh` keys installed modules by the package lock and reuses a completed build, while constructing new output in a temporary directory.
This change similarly reuses build inputs and lets the existing build system validate freshness.
The current workflow already caches Cargo artifacts and package downloads, and Lake already checks each project's build traces.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| Cache Lake builds, run independent model groups together, and reduce debug information | Retains every check, shares full models and broken variants among four workers and keeps line-level debug locations. | The initial run spent 36 seconds on Lean and 90 seconds on serial models. |
| Share one Cargo target directory across slots | Reuses more artifacts, but slot cleanup and concurrent builds would share ownership and the hook assumes a local target. | Slot release owns its ignored files and the context hook reads `target/debug/ac`. |
| Keep the existing serial pipeline | Adds no scheduling or cache machinery, but repeats the measured costs. | The warm run still spent two minutes in TLC under contention. |

## Local verification

The [runner](../../tools/xtask/main.rs) checks generated files before starting the [independent model and build checks](<reviews/Local Verification.md>).
On a 36-CPU Linux host, one isolated run spent 276 seconds in the workspace command tests and another 252 seconds in Playwright.
The local runner builds and checks the web application before overlapping Playwright with the Rust tests.
The Rust tests run in [two launchers](<reviews/Local Verification.md#two-rust-launchers>) that share the same thread budget.
Playwright reads the host debug executable and built assets while Cargo targets the explicit host triple in a separate output directory.
Both runners finish before the native observer rebuilds the shared dashboard.
Either failure fails verification.
The [local budget](<reviews/Local Verification.md#local-test-threads>) reserves four workers for Playwright.
With at least ten available CPUs, the Rust harness gets the remainder up to twelve threads. This counts test workers. Each can launch more processes.
With fewer CPUs or an unavailable count, the suites run in sequence with the usual six Rust threads.
Use an explicit `RUST_TEST_THREADS` setting to keep the suites serial on a constrained host.
The total includes the work before and after both suites, so adding individual phase times would double count the overlap.

## Machine-wide verification lanes

The accepted CPU-fit rule above is local to one process: it sizes Rust test threads and browser workers and explicitly does not cap a whole execution or its memory. Separate checkouts run by the same OS account on one machine shared nothing, so five complete runs could each apply that rule to the whole host budget and exceed it together.
The [Linux admission boundary](../../tools/xtask/verify.rs) now reads the machine's online CPUs, keeps up to four CPUs outside verification when that does not reduce the number of ten-CPU lanes, and divides the rest into disjoint lanes.
The lane count comes from those CPUs, so a 36-CPU host has lanes 0-10, 11-21 and 22-31 with CPUs 32-35 outside verification; a 20-CPU host has two lanes of ten; a ten-CPU host keeps its one ten-CPU lane; and a two-CPU host has one lane and retains the other CPU for interactive work.
A run waits for one lane lock in the user's persistent per-account directory, which separates same-account deployments from other OS accounts on the host, then restricts itself to the intersection of that lane and any CPU affinity it inherited.
The lease descriptor is passed to child processes without `FD_CLOEXEC`, so every descendant holding it shares the same `flock` open file description; the lease stays held until the last such process exits, even when xtask is stopped by SIGTERM or SIGKILL. A child that explicitly closes inherited descriptors is outside this guarantee.
The restriction is set on the verification process before it starts workers, so threads and every later child inherit it.
This covers the parts the local thread rule cannot bound: Cargo builds, TLC JVM processes, native test runners and browser processes.
The existing generated thread count still receives the lane's effective CPU count through `available_parallelism`; the Lean proof and translation comparison for that selection remain unchanged.

On the 36-CPU host, four simultaneous reservation probes held their leases for 2.5 seconds.
Three entered lanes 0-10, 11-21 and 22-31 with zero wait and every grandchild reported exactly its parent's mask.
The fourth waited 2.60 seconds for lane 0-10 to become free, then entered the same lane; all four succeeded.
Locks are released by the operating system when the last process holding the inherited descriptor exits, so an interrupted run may keep its lane until its remaining children finish and leaves no stale claim to recover after they end.
The boundary is Linux-specific because a full local verification already requires Linux; the non-Linux path still serializes full verification with its single machine lock and does not inherit the lease descriptor, and CI runs the lane cases as part of `ci-test`.

## Hosted measurement

The private-repository runner has two vCPUs and left them idle during wait-bound tests, so the hosted workflow runs Rust tests with eight threads and Playwright with four workers, while local runs keep their defaults.
Playwright expectations wait ten seconds because the page polls every three.
A Cargo.lock change used to miss the Cargo cache, which cost 70 seconds of cold bootstrap build and 40 seconds to save the new entry.
The workflow now restores the nearest earlier entry, builds without incremental data and saves caches only from main.

| Step (seconds) | Warm, PR 60 | Lock change, PR 63 | Fallback restore, PR 65 | Warm, PR 65 |
|---|---|---|---|---|
| Cache restores | 63 | 6 | 64 | 65 |
| Bootstrap | 59 | 130 | 57 | 47 |
| Lean | 18 | 50 | 64 | 20 |
| TLC models | 98 | 129 | 108 | 98 |
| Rust tests | 52 | 56 | 54 | 65 |
| Playwright | 65 | 69 | 67 | 66 |
| Cache save | 0 | 36 | 47 | 0 |
| Whole job | 6m34s | 9m0s | 8m21s | 6m43s |

The fallback column predates saving only from main, so its 47 seconds of saving no longer occur and its job time would be about 7m30s.
A change to Lean specs adds the 30 to 45 seconds of Lake rebuild to a warm run, which puts that case at about 7m20s.
The floor is CPU: Lean, TLC, Clippy, tests and browsers need about 450 CPU-seconds, which is 225 seconds on two vCPUs, plus about 110 seconds of cache restore and bootstrap.

## Smaller alternative

Considered timing alone.
Dropped because observation would not reduce the measured repeated work or slot output.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
| --- | --- | --- | --- |
| Browser count, parallel Rust width and whether to overlap the two pairs | [Lean](../../crates/ac-cli/src/docs/spec/Contract.lean) | The [generated functions](../../tools/xtask/generated.rs) run before the project is built | Translation comparison |
| Observe CPU availability and explicit thread settings, launch and join the suites | Handwritten | The [runner](../../tools/xtask/main.rs) reads OS observations and waits for child processes | [Isolated harness and failure observations](<reviews/Local Verification.md#local-test-threads>) |

## Recommendation

Reuse Lake artifacts on CI with the Lean toolchain and sources in the key, and leave freshness validation to Lake.
Run the full searches first and let the next free worker take the next model or broken variant. Each run has its own metadata and JVM temporary directory.
On a shared 36-core host, `cargo xtask model-check` took 69.58 and 77.66 seconds with fixed groups and 39.51 and 42.12 seconds with four workers sharing the work. User CPU stayed between 398 and 429 seconds.
All four runs observed the same 24 models, state counts and 63 expected invariant violations. This measures the model phase alone, and a hosted runner with fewer cores may differ.
With warm caches, `cargo xtask test slots` took 13.3 to 13.4 seconds with all eight Lean builds and 4.5 to 4.6 seconds with just its own build and comparison. Both ran the ten process tests.
A failing broken variant prints TLC's output, and every worker's failure is printed before the run fails.
Set Cargo development debug information to line tables and report elapsed phase times with the system `time` command.
The hosted cache service evicts entries under its storage limit; this does not create a shared slot cache.
Reconsider concurrency if a hosted runner has insufficient memory or measured wall time regresses.

## Acceptance

A full `make verify` succeeds with all normal and broken models, Rust tests and browser checks, and reports phase times.
Compare observed elapsed time and target directory size before and after on the same machine; hosted cache performance requires a CI run.

## Review

Two independent read-only shipment reviews examined commit `ede83a0` before the repair.
The gate and concurrency review blocked on the immutable Cargo cache key; it did not inspect TLC internals or run CI.
The cache and resource review blocked on that key and on parallel TLC processes sharing extracted temporary modules; it did not run verification or hosted CI.
The parent accepted both findings and repaired them in `fcab716`.
The cache reviewer then passed those two repairs at `fcab716`, without running the pipeline or hosted CI.
Concurrent invocations of the same model in one slot still share its metadata and temporary paths, as they already shared metadata before this change.
The Cargo cache remains immutable for ordinary source changes under the same key; changing that policy is deferred until hosted cache transfer cost is measured.
The review also identified that this change does not itself cap future handwritten source growth; the parent retains that limitation rather than introduce an unmodeled line-count rule.
