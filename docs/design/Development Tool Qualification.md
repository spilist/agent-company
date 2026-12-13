Tool trials record which checks we use, what they cover and when to reconsider alternatives.
The [runner](../../tools/xtask/main.rs), [tool pins](../../tools/xtask/pins.rs), [web lockfile](../../web/package-lock.json) and tool configurations own execution; this page records scope and observations.

## Decisions

| Tool | Decision and observed benefit | Limits and reconsideration |
|---|---|---|
| Oxlint 1.96.0 | Adopt correctness checks over the 17 authored web source, build and test files; a duplicate key in a Svelte script fails | Script-block checks do not establish template correctness or type-aware Svelte coverage; retain Svelte/TS/accessibility checks |
| rev-dep 3.4.0 | Adopt cycle, unresolved-import and browser-source dependency-boundary checks; a Svelte/TS cycle and source-to-test import both fail | Script imports are analyzed; markup-only references and styles are outside its graph |
| cargo-deny 0.22.3 | Adopt RustSec advisory and registry/Git source checks; current lockfile passes, known vulnerable and unapproved Git-source fixtures fail | Network/database failures are unavailable evidence; this does not audit all source code or establish license policy |
| tsrs 7.1.0-beta.tsrs9 | Defer replacing the pinned stable TypeScript 7 checker; the registry and upstream describe this release as beta | Reconsider on a stable release and qualify Svelte integration and diagnostic compatibility on owned files before timing comparisons |
| cargo-nextest 0.9.152 | Defer replacing `cargo test`; the last full run's Rust test groups took 0.60, 0.21, 0.05, 0.58, 1.37 and 1.20 seconds | This is one observed run, not a performance comparison; benchmark when test isolation, scheduling or latency becomes an actual constraint |
| sccache and linker changes | Retain the current build path | Compare cold, warm, no-op and small-edit costs on the same revision and host if builds become a bottleneck |
| [cargo-gc](https://github.com/leostera/cargo-gc) 0.2 | Keep optional for disk pressure in long-lived targets | In the [cache trial](#cache-trial), eviction saved 27% but made returning to the oldest configuration expensive |
| [Anneal](https://github.com/google/anneal) 0.2.0-alpha.18 | Keep the existing Lean generation and checks | The [rotation trial](#rotation-trial) caught a mutation but needed extra proof code and produced a tainted receipt |

Oxlint's [supported inputs](https://oxc.rs/docs/guide/usage/linter) include Svelte script blocks; its JavaScript plugin support does not imply complete Svelte-template analysis.
Rev-dep's [Svelte support](https://rev-dep.com/docs/other-concepts-and-features/svelte-support) describes script-based resolution and its markup/style limits.
Its unresolved-import exception is exactly `$app/paths` in `src/routes/+page.svelte`, whose virtual-module resolution belongs to SvelteKit and is exercised by the build and browser checks.
Do not broaden this to an arbitrary `$app/*` exemption.
The [configuration](../../web/.rev-dep.config.json) prevents browser source from importing tests or build/configuration entry points without inventing unused architectural layers.

The [tsrs introduction](https://oxc.rs/docs/guide/usage/typechecker) explicitly targets TypeScript 7.1 beta; a prerelease is not justified merely by its implementation language or advertised speed.
The [nextest runner](https://nexte.st/docs/running/) offers useful scheduling and result facilities, but adopting it needs an observed benefit for this small suite.
The [advisory](https://embarkstudios.github.io/cargo-deny/checks/advisories/index.html) and [source](https://embarkstudios.github.io/cargo-deny/checks/sources/index.html) checks cover different risks from cargo-shear's unused-dependency detection.

## Qualification evidence

The probes used Linux x86_64, Node 26.14.0, the pinned tool versions and copies of this repository's 17 authored web inputs.
Positive and deliberately invalid fixtures ran outside the checkout; no findings baseline or lint suppression was generated from the probe output.

| Observation | Result |
|---|---|
| Current web source, generated company input and configuration | Both new web checks passed |
| Svelte script with duplicate object key | Oxlint exit 1 with `no-dupe-keys` |
| Missing import from a source file | rev-dep exit 1 with the exact unresolved import |
| Browser source importing an existing test | rev-dep exit 1 with the named module boundary |
| Svelte component importing TS that imports the component | rev-dep exit 1 with the cycle path |
| Current Cargo lockfile | cargo-deny advisory and source checks passed |
| Isolated `time = "=0.1.45"` dependency | Advisory check exit 1 for `RUSTSEC-2020-0071`; fixture code was not built or run |
| Optional dependency on the same vulnerable release | Independent review observed a false green with default features; the repaired gate uses `--all-features` and rejects it |
| Isolated dependency from an unapproved local Git repository | Source check exit 8 with `source-not-allowed` |

The first copied-web positive control omitted the generated company JSON and correctly failed unresolved-import detection; it was repaired before comparing the negative fixtures.
The first cargo-deny negative invocation placed `--config` after its subcommand and failed argument parsing; only the corrected runs above qualify the detectors.
Raw outputs are retained with the operational evidence for the intent-restoration issue.
The [independent shipment review](<reviews/Foundation Shipment.md>) records the optional-feature omission and its repair.
Individual web probes took approximately 0.05–0.10 seconds on this host; this is a qualification observation, not a cross-tool speed claim.

The release archive pins cover Linux x86_64/ARM64 and macOS ARM64 for cargo-deny; its release did not provide an Intel macOS archive, so that bootstrap recipe uses the exact locked crate release.
Only Linux x86_64 was executed here; the other recipes remain unqualified.
Oxlint and rev-dep retain their upstream MIT package licensing, and cargo-deny retains its Apache-2.0/MIT release licensing; no upstream source was copied into the runtime.

## Cache trial

On revision `26167a16`, run `cargo check --offline --locked -p ac-agents` and `cargo gc check --offline --locked -p ac-agents` in separate empty target directories on the same host.
Alternate which runs first while varying `RUSTFLAGS` from `--cfg probe_0` through `--cfg probe_10`.
The default retention reduced allocated space from 1,289,116 to 938,596 KiB.
Cold checks took 8.07 and 8.13 seconds, respectively.
Three unchanged runs at the last setting had medians of 112 and 155 ms.
Returning to the first setting took 131 and 9,234 ms.
Three subsequent whitespace edits to the library root had medians of 246 and 272 ms.
This synthetic configuration churn measures eviction on one package.
Slot release also manages non-Cargo files, so this trial retires no cleanup code.

## Rotation trial

A standalone request paired the generated [Rust function](../../crates/ac-cli/src/workspace/worker/rotation_generated.rs) `enabled_for_rotation` with [its Lean definition](../../crates/ac-cli/src/journal/spec/Rotation.lean) on `26167a16`.
The proof covered all four combinations of the two Boolean inputs and failed when the Rust expression lost the negation of `skipped`.
The host lacked supported elaborator isolation, so the [alpha verifier](https://github.com/google/anneal/blob/main/docs/alpha.md) marked the local result as tainted.
The experiment used 65 lines across specification and proof modules for one isolated function.
Reconsider when a contained run can reuse the specification directly and retire an existing check with equivalent coverage.
