What a verification run may skip, reuse or share, and how CI divides it.

[Development](../../docs/Development.md#verify-a-change) says which command to run; this page serves whoever changes the runner.
A change or earlier result that cannot be read selects the full checks.
A pull request whose merge commit has unexpected parents fails the plan instead.

## Documentation-only scope

A change runs only the documentation and structural checks when [every changed path](scope.rs#document_path) meets all of these:

- It is not hidden, lies directly in `docs/design/reviews/` and ends in `.md`, `.yaml` or `.yml`, but not in `.spec.md`, `.fixture.md` or `.test.md`.
- No tracked file names that path literally. A local run searches both the branch head and `origin/main`.
- For a local run, the tree is clean.

Decision records, agent prompts, reviewer settings and workflow files always run in full, and so does an empty change.
A program that reads review records must first take its inputs out of this scope.

## Browser tests

[playwright_scope](scope.rs#playwright_scope) chooses the specs for local runs and pull requests alike:

| Changed files | Specs |
|---|---|
| Only Lean sources, their toolchain or review Markdown | None |
| Anything else except the spec edits below, or an unreadable difference | All |

Editing existing or adding new top-level `web/tests/*.spec.ts` files with simple names runs those specs, even alongside the exempt paths.

## Reusing a result

- A full local pass is reused only for the same clean tree, checkout, scope, tool versions, installed browser and environment. [The fingerprint](reuse.rs#fingerprint_for) lists them.
- A model result is kept while its [declared inputs](#kept-model-results) are unchanged. Rust and browser tests always run.
- A pull request reuses its latest earlier CI run only for the same head, base and merged tree, when every suite passed. Documentation is checked again, and a manual rerun never reuses.
- A result for the documentation-only scope never stands for a wider change.
- A push to main skips the suites only when the merged pull request verified the same tree and base.

When the base moves, even a disjoint edit to review prose can change an input read by new code.
Code changes therefore run in full again, while review prose alone still gets the documentation check.
CI still verifies the merge result after a local pass.

## Local capacity

On Linux, runs of one OS account share [CPU lanes](lanes.rs#reserve) across every checkout. Elsewhere one run at a time holds the machine.
A lane has at least ten CPUs where they fit, and up to four stay free for interactive work.
A run takes every lane that is free when it starts, so a run alone uses them all and a later one waits for the first to end.

The run holds a file lock for each lane that its child processes inherit and binds them all to those lanes.
The lanes therefore stay taken until the last child exits.
A child that explicitly closes inherited descriptors is outside this guarantee.
The non-Linux path serializes full verification with its single machine lock and its children do not inherit the lease descriptor.
A run whose tree changes while it waits stops instead of certifying another tree.

With ten or more CPUs, the steps overlap; an explicit `RUST_TEST_THREADS` keeps them in sequence and limits how many run at once.
[Proofs run beside the builds](verify.rs#prepared), and Clippy, web lint, the daemon and the search for file loops beside the Rust and browser tests, because the slowest browser files leave part of the lane idle.
The first step that fails [stops every other step and its descendants](overlap.rs#all) and is the last line of the output. A step's new launches fail once stopping begins; its descendants are stopped, killed and reaped before the lane is released. The Rust and browser tests are one step, which fails after its last check.
A model that was stopped keeps neither a pass nor a failure.
Off Linux the tests, daemon and lint still run one after another.

Files under `ac-verify/` in the shared Git directory hold timings and reuse marks and can be deleted.

## Order and shares

[Local verification](rust_parts.rs#checks) starts each process test in its own launcher, and each part of a [spec file](web.rs#spec_checks) in its own launcher with up to two browser workers.
On Linux, `cargo xtask web-verify` reserves the same lanes and runs the same browser parts with the [local worker limit](web.rs#local_workers) across all parts; an explicit `RUST_TEST_THREADS` also limits that budget.
Each launcher keeps its own time limit.
Hosted browser jobs keep their CI shards and worker configuration.
A part holds about ten tests, because a longer file would run on alone after everything else and each launcher costs several seconds of browser start.
Every check runs even after another failed. A failed one prints its whole output.
The test tool's own listing is the only statement of what must run. Browser discovery runs inside the same sandbox as the tests, and is skipped when no spec is selected. Results are compared with that listing as a multiset, including counts, so a missing test, an extra test or a test run twice fails in [one place](suites.rs#gaps).
A lane has two shares for each CPU.
The [local budget](verify.rs#plan_suites) caps the requested shares at this capacity.
A process test takes one share, a unit-test part two and a browser part two per worker.
A single worker can run alone on a one-share budget. The [scheduler cases](suites.rs#cases) exercise a reachable mixed queue and a narrow lane.
The test runner is set with Cargo's host target key on the command line, so a developer's target runner configuration cannot replace it and no separate target directory is built.

The [root manifest](../../Cargo.toml) optimizes the few libraries that take the most time in process tests, for `ac` and its tests alike.
Both use one profile, target folder and feature set, so `ac` is compiled once. A test build with its own target or profile compiles everything again and makes a finished slot too large to keep.

The process tests ask their server for a pass every quarter second through `AC_PASS_MILLIS`.
It can only shorten an interval, as `AC_FULL_CHECK_MILLIS` does for the minute between full delivery checks, and an installed service sets neither.
The [browser fixture](../../web/tests/workspace-fixture.ts) makes the page poll five times sooner, except where a test drives the page's clock.
A test that proves something did not happen counts passes or polls, so a shorter interval leaves it the same evidence.

Fixtures map `ac` to this checkout, and tests see what the company sees.
A folder with only this checkout's areas empties the Files screen that the capture rules inspect, so a file row that is too small passes them.

## Kept model results

A model gives the same answer for the same inputs, and all of them can be [declared](formal.rs#Checker::inputs).
They are every file in its specification folder, any module or configuration at the root of the checkout, the checker command with its bounds and options, the TLC archive, the Java program, version and option variables, and this runner.
Local verification reuses a pass under a day old while those are [unchanged](passed.rs#Book).

- A rerun, forced or not, drops the kept pass before it starts.
- A failure replaces the kept pass. The same inputs are never kept again, even after another version passed in between.
- Inputs that change during the run leave nothing kept.
- A lock covers each read and write of a record.
- A tree on which a model failed and then passed gets no whole-tree marker.
- A run removes its own tree and scope's marker before it starts and writes one only when it passes. A failed or killed run leaves none.
- A failed verification, documentation run, `cargo xtask suites` or `cargo xtask rust-test` also removes any marker its tree has by then, so a run that overlapped it and passed is not reused. Other commands do not.
- The marker of a full verification counts only while every model's pass still stands, even if that run reused none. A later failure, a missing or damaged record and a pass over a day old all make verification run again.
- A damaged record counts as no pass, the output names its model, and the next pass replaces it. The failures it held are forgotten.
- The marker of a documentation-only pass does not depend on the models.
- The last line and the marker say how many models ran and how many were reused. A run that reused any records no verification time.
- `AC_VERIFY_NO_REUSE=1` runs them all. `cargo xtask model-check` always does.

Hosted jobs call `model-check`, and a run with `CI` or `GITHUB_ACTIONS` set neither reads nor keeps a pass. A model that starts in such a run still drops its kept pass.

A prototype traced the files each test read and kept its pass while they were unchanged. It missed a file opened folder by folder, which gave a false pass.

## Hosted CI

The [workflow](../../.github/workflows/verify.yml) plans the scope, then runs proofs, Rust, documentation and web side by side.
The final `verify` job accepts a skipped suite only where the plan excluded it.

- Drafts skip the suites; marking a pull request ready starts them.
- Rust runs in five parts: four take every fourth test of each binary, and the [last](rust_parts.rs#verify) builds the terminal server and runs the checks that need it. The browser tests run in [five](web.rs#hosted). [One list](ci_reuse.rs#SUITES) sets how many parts a suite has. A failed part does not stop the others.
- Every browser part builds `ac` and the pages, because sharing the build would make one wait for the other. Only the last runs lint and check.
- Only a successful run on main writes the shared tool and download caches, and a miss still runs every check.
- Rust, documentation and web jobs restore the [compiled third-party crates](../../.github/actions/verify-setup/action.yml). A change to a Cargo manifest, the lock file, the toolchain or this workflow compiles them again.
- Hosted runners have no pnpm, so `cargo xtask ci-packages` downloads the version in `package.json` against the SHA-256 in [the tool pins](pins.rs). Change both together.
- Nose is unavailable there, so the local gate covers it.
- `cargo xtask non-linux-build` compiles the runner for macOS.
- A run or job list longer than one page, a missing or repeated ID, or a marker that is not unique, completed and successful also selects the full checks. A newer run is passed over only when GitHub names another pull request for it.
- A bigger runner would shorten the run further but costs hosted minutes, so that choice is the commander's.
- The [cache seed](../../.github/workflows/lean-seed.yml) for proofs and compiled third-party crates is a separate workflow, because landing waits for all of Verify to succeed and an optional job there could delay or fail a release.
- Should a pull request review job with a repository secret be added, it never runs pull request code, merges or approves. Before any checkout it checks that the pull request is open, not a draft, from this repository and opened by its owner; `pull_request_target` alone does not ensure this. Its secret stays in an environment limited to this repository, and its token has the least permission it needs.

The run summary shows each phase's time; overlapping rows must not be added together.

## Web packages

`prepare::packages` installs the named projects of the pnpm workspace; an Overlord build names only its own.

- It runs pnpm inside the target folder, because Corepack reads the pinned version from the working directory and ignores `--dir`.
- It refuses to start when the root `node_modules` or a project folder is reached through a link, because it would write to or delete from another checkout. The web builds, lint and check refuse a linked `web/node_modules` for the same reason.
- It replaces a tree that npm left, which pnpm would keep, and one with absolute links, which an older slot made to the main checkout and pnpm would write through. It fetches every package first, so a missing pnpm or registry removes nothing. Delete that step once no checkout switches to a revision that used npm.
- Before installing, it makes the root `node_modules` ignore itself. Revisions before pnpm do not ignore that folder, and installing one of them needs a clean checkout.

## Isolation

On Linux the [launcher](../isolated.rs#sandbox) enforces isolation with namespaces and stops a command after 20 minutes.
A run also fails when processes outlive its test for three seconds.

The namespace has its own network, an empty home and `/tmp`, no `/run`, a read-only checkout and stubs for `ac`, `overlord` and `tmux`, so an attempt on the operator's state changes nothing.
The hosted Rust jobs also [trace](../isolated.rs#audit) every file and connection call and fail when a test tries, though the trace can miss an indirect attempt.
They build a pinned strace, because releases before 7.4 can [end a run early when a traced process is killed](https://github.com/strace/strace/issues/433).
Local runs and the hosted browser tests leave that out, because the tracer took half the CPU of the process tests and a third of the browser tests'.
A Rust test that tries and then passes on a fallback is therefore found by the hosted run, before a merge.

The lane lock alone cannot prove cleanup because the launcher closes the lease descriptors before executing Bubblewrap.
A cancellation probe starts a step that keeps spawning children while holding an inherited lock, and verifies that the cancelled step releases it.
Tests that deliberately connect to a closed port still depend on nobody reusing it before the refusal. Check the observed endpoint if a refusal assertion fails.

On other systems the [portable mode](../isolated/portable.rs) only redirects paths and settings into a private folder and fails when the checkout changes.
It is not a sandbox, so its [scope line](../verification_scope.txt) leaves the isolation proof to Linux CI.
Compilation, proof and model tools, repository checks such as `ac docs check` and `ac company describe`, package tools and advisory downloads remain trusted host operations with their normal caches.
