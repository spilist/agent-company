---
profile: design
---

Verification consumes repeated build time and slot disk space, while its phases have no elapsed-time output.
Developers and CI need the same checks with less repeated work and visible costs.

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
