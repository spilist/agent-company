---
profile: design
---

Verification consumes repeated build time and slot disk space, while its phases have no elapsed-time output.
Developers and CI need the same checks with less repeated work and visible costs, as described in [development](../Development.md).

## Existing practice

The legacy runtime's `bin/orch-web-build.sh` keys installed modules by the package lock and reuses a completed build, while constructing new output in a temporary directory.
This change similarly reuses build inputs and lets the existing build system validate freshness.
The current workflow already caches Cargo artifacts and package downloads, and Lake already checks each project's build traces.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| Cache Lake builds, run independent model groups together, and reduce debug information | Retains every check, bounds parallel model groups to three and keeps line-level debug locations. | The initial run spent 36 seconds on Lean and 90 seconds on serial models. |
| Share one Cargo target directory across slots | Reuses more artifacts, but slot cleanup and concurrent builds would share ownership and the hook assumes a local target. | Slot release owns its ignored files and the context hook reads `target/debug/ac`. |
| Keep the existing serial pipeline | Adds no scheduling or cache machinery, but repeats the measured costs. | The warm run still spent two minutes in TLC under contention. |

## Hosted measurement

The private-repository runner has two vCPUs and left them idle during wait-bound tests, so the hosted workflow runs Rust tests with eight threads and Playwright with four workers, while local runs keep their defaults.

| Step (seconds) | Before, main run 48209939361 | After, PR 60 run 48231153183 |
|---|---|---|
| Cache restores | 64 | 63 |
| Bootstrap | 78 | 59 |
| Lean | 47 (sources changed, partial cache) | 18 |
| TLC models | 111 | 98 |
| Rust tests | 104 | 52 |
| Playwright | 196 | 65 |
| Whole job | 10m49s | 6m34s |

## Smaller alternative

Considered timing alone.
Dropped because observation would not reduce the measured repeated work or slot output.

## Rule placement

This design introduces or changes no decision, transition or selection.

## Recommendation

Reuse Lake artifacts on CI with the Lean toolchain and sources in the key, and leave freshness validation to Lake.
Run the existing model groups concurrently with distinct metadata and JVM temporary paths and unchanged broken-variant expectations.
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
