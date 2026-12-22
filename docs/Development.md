The Rust CLI checks document contracts, preserves conversations, admits GitHub issues, serves a live workspace, and records operational work using Lean-defined rules.
The [document](<../crates/ac-cli/src/docs/Document Contract.md>), [conversation](<../crates/ac-cli/src/conversations/Conversation Contract.md>), [issue](<../crates/ac-cli/src/issues/Issue Contract.md>), [journal](<../crates/ac-cli/src/journal/Journal Contract.md>), [slot](<../crates/ac-cli/src/slots/Slot Contract.md>), and [workspace](<../crates/ac-cli/src/workspace/Workspace Contract.md>) contracts own their proof and execution boundaries.

## Setup

To use ac in another repository without changing ac, follow the [installation draft](Installation.md) instead; it needs neither Lean nor Java.

Install rustup and the Node.js version in `.node-version`, then run these commands from the repository root with tar, gzip, Linux `flock` and Java 11 or newer available:

```sh
cargo xtask bootstrap
cargo xtask verify
cargo xtask install
ac --help
cargo xtask company-view
```

`cargo xtask bootstrap` installs the repository Git hooks.
Run `cargo xtask hooks` to install them separately.
The pre-commit hook protects the root `AGENTS.md` and the pre-push hook checks outgoing history under [worker publication](Landing.md#worker-publication).
If an existing `core.hooksPath` is configured, setup preserves it and you must integrate both hooks there.
Git permits deliberate bypass with `--no-verify`, so this is a local guard rather than a server-side policy.

`cargo xtask install` uses Cargo's standard installation directory, normally `~/.cargo/bin`; ensure it is on `PATH`.
Run it again after updating the checkout, or use `cargo xtask install /chosen/directory` to install under that directory's `bin`.
The optional voice proxy uses a separately managed loopback transcription service at `http://127.0.0.1:7379` or `OVERLORD_VOICE_URL`. The repository does not install a speech model or server.

For the daemon, `cargo xtask overlord-web` builds the dashboard with the npm lockfile and `cargo xtask overlord-build` embeds it in the locked Rust release.
The runner invokes the installed Svelte checker, TypeScript compiler and Vite directly, then verifies the 100 KiB compressed index limit with gzip.
Use `cargo xtask install-overlord "$PWD/target/staged"` to build and install only `bin/overlord` under that prefix.
Omitting the argument uses `PREFIX` or defaults to `~/.local`.
Use a staging prefix for an existing service and follow the [handoff procedure](<design/reviews/Native Worker Observations.md#installed-source-and-upgrade>).
Neither `cargo xtask install` nor `./install.sh` restarts Overlord.
Run `cargo xtask worker-observers` for the native suite and daemon-to-seat tests included in the Rust job.
Verification builds and runs the checkout directly, so an older installed binary cannot mask a source change.

The [tool archive recipes](../tools/xtask/pins.rs) pin versions and SHA-256 digests; binaries install under `.tools/bin` and elan uses its standard user directory without changing shell profiles.
Cargo-deny has no upstream Intel macOS archive for the selected release, so that recipe installs the exact locked crate release into `.tools`.
Rust and Lean versions come from their repository toolchain files.
Linux and macOS archive recipes cover x86_64 and ARM64; the verified host and CI runner are Linux x86_64.
The [CI workflow](../.github/workflows/verify.yml) classifies changes before running formal proofs, Rust with native observers, documentation and web in parallel. The `verify` job checks their results.
Open the workflow run summary to see command-relative phase timelines with elapsed seconds and pass or fail.
Parallel or nested rows overlap and must not be added together; GitHub job duration includes setup outside xtask.
Local verification prints the same phase report to stderr, including CPU reservation time when applicable.
The Formal job restores only the pinned Lean and TLC tools, Cargo registry and xtask build directory, separately from the Lean build cache. It never falls back to the shared workspace archive; only a successful Formal job on main seeds its tool cache. A miss still runs proofs, generated freshness and both successful and intentionally broken TLC cases.
Draft pull requests skip the suites; marking them ready triggers verification without a new commit.
The plan rejects a pull request when the checked-out merge parents do not match the event; only a verified pair can proceed to the suites.
An unreadable diff for a matched pair runs the full suites.
Only visible review records directly under `docs/design/reviews/` with a `.md`, `.yaml` or `.yml` extension qualify for documentation-only verification.
Files ending in `.spec.md`, `.fixture.md` or `.test.md` require full verification.
A literal path reference anywhere in the tracked merge tree also requires full verification.
Local verification checks references at both the branch head and `origin/main`.
The [ownership rule](Documentation.md#ownership) keeps directory readers outside this boundary.
Decision records, agent prompts, reviewer configuration and workflow YAML all require full verification.
An empty or unreadable diff or a dirty local tree also runs full verification.
On a new pull request event for an unchanged head, the plan can reuse the latest prior Verify run for that pull request if it passed on the same base and merged tree. Manual reruns keep the original scope checks.
The recorded attempt must have passed all four suites. The new run checks documentation again and names the earlier run in the step summary.
A skipped suite, missing receipt or API failure prevents reuse.
When the base moves, even a disjoint edit to review prose can change an input read by new code. Code changes therefore run in full again, while review prose alone still gets the documentation check.
A base update alone does not trigger a pull request event.
The ADR profile and its Rust–Lean comparison share the same file selection.
The documentation job uses Rust, Node and its structural tools without checking Java or provisioning Lean and TLC.
Docs and Web share only cached Cargo downloads and the registry index; neither restores the workspace tool archive or compiled outputs.
A successful Docs job on main is the only writer for that cache. A cold key may compile and download more until a full main run or an explicit main dispatch seeds it.
A push to main still runs the plan and aggregate. It skips the four suites only when the successful pull request run identifies the same merged tree and base. Missing or inconsistent evidence runs full CI.
The [CI speed design](<design/CI Speed.md>) records the timing baseline behind this split.
On full runs the documentation job also cross-checks the macOS xtask build and runs `cargo xtask ci-static` for Rust formatting, context hook preparation and Clippy alongside the Rust test job.
The hook build reuses the local executable built for documentation. Rust process tests prepare their own hook fixtures.
Run `cargo xtask-meta ci-test` for the same scope, aggregate and cache cases as the plan job.
Hosted verification runs those cases in Plan only; local full verification runs them explicitly, apart from the hook fixture.
The [verification efficiency design](<design/Verification Efficiency.md>) records its timing, cache and model scheduling choices.
Local verification checks Rust formatting for the workspace and tools after isolation and slot setup.
It runs the documentation and structural checks right after the tool doctor, so a document, source language or file length error fails before the Lean build, models and test suites.
On a clean change in the documentation-only scope, local verification skips the machine and lane reservation and runs only the documentation and structural checks, then prints the scope and changed files and records the scoped reuse marker.
Changes outside that scope run the full local verification.
On Linux with at least ten available CPUs and no explicit `RUST_TEST_THREADS`, local verification overlaps the model checks with hook tests, Clippy and web preparation after Lean and generated freshness pass.
Both sides must finish successfully before Rust tests and Playwright run concurrently.
Local verification and [the CI plan](../tools/xtask/ci.rs) share a handwritten rule for Playwright.
Changes confined to Lean specifications, their toolchain or Markdown under `docs/design/reviews/` skip the browser suite.
Editing existing or adding new top-level `web/tests/*.spec.ts` files with simple names runs those specs, even alongside the exempt paths.
Other changes, including Rust, shared styles, fixtures, most documentation and unknown paths, run the full suite. An empty or unavailable diff also selects the full suite.
Local verification includes untracked files and changes since the merge base with `origin/main` and records the selection in its reuse fingerprint.
The CI web job skips browser setup and execution for an empty selection while retaining its other checks. A main push that needs verification selects the full suite.
Local verification reserves four browser workers and uses [six to twelve Rust test threads](<design/Verification Efficiency.md#local-verification>) according to the available CPUs.
An explicit thread setting keeps both pairs serial.
A successful full local run starting and ending on the same clean Git tree records the full tree ID and elapsed milliseconds in the shared Git directory under `ac-verify/`.
The first two hex digits select one of 256 files. Installation reads the last successful local measurement only when the full tree matches. A collision leaves the displaced tree unmeasured.
It measures the checks inside xtask and excludes Cargo startup and building xtask itself.
These disposable timings can be removed without affecting verification or installation.
Use `cargo xtask web-lint` for notices, rendered style tokens and web source lint.
The web validation entry builds or obtains `ac` once and passes it to the consumers; local full verification passes along the executable it already used for documentation.
A worker pushes its commit on its [handoff branch](<Landing.md#worker-publication>) (`worker/<session>@<task>`) before reporting so another machine can fetch and continue it; the queue and started workers fetch missing commits from those branches when needed.
A passing run with stable inputs records a reuse marker under `ac-verify/reuse/` with the tree, elapsed milliseconds and a fingerprint of scope, OS, architecture, slot-vs-main mode, explicit thread setting and tool versions (rustc, cargo, node, npm, lake, bwrap, strace, java, Playwright).
Both Linux and macOS require a successful, nonempty Playwright CLI version observation.
On both Linux and macOS the key includes names, modes and contents of the installed Chromium headless shell selected by the Playwright manifest under the configured browser root (`PLAYWRIGHT_BROWSERS_PATH`, otherwise `~/.cache/ms-playwright` on Linux or `~/Library/Caches/ms-playwright` on macOS). Missing, unreadable or unsupported browser inputs prevent reuse. The observations before and after a run must agree to save a marker.
A later `cargo xtask verify` on the same clean unchanged tree, matching scope and matching fingerprint returns immediately with a reuse line; a different tree, scope, dirty tree, changed tool/environment or `AC_VERIFY_NO_REUSE=1` runs the checks for that scope, and an out-of-scope change never reuses a documentation-only marker. The marker is written only after the invoked scope passes, and CI still verifies the integrated merge tree.

On Linux, full local runs under the same OS account coordinate across checkouts and clones on the same machine.
Separate OS accounts on the same host use separate lock directories and do not coordinate, so this boundary covers same-account deployments.
They reserve one of the machine-wide CPU lanes before starting: up to four CPUs left after keeping every ten-CPU lane, or one quarter on smaller machines, stay outside verification lanes for interactive work and installation.
The remaining online CPUs form lanes at least ten CPUs wide where that many fit; the lane count and sizes follow the machine rather than a host name.
For example, a 36-CPU machine has lanes of 11, 11 and 10 CPUs with four CPUs outside the lanes.
A run holds one lane's file lock with its descriptor inheritable by child processes, and sets its own and all later child processes' Linux CPU affinity to that lane, so Cargo builds, model checkers, tests and browsers cannot overlap another run's CPUs even if only the verifier is stopped.
An interrupted run keeps its lane until the last descendant holding the inherited descriptor exits.
Runs without a free lane wait, report that wait separately from verification time, and remain subject to the same complete checks.
A run that starts clean and changes while waiting stops instead of certifying a tree different from the one it queued for.
The effective affinity tells the existing Rust and browser budget its available CPUs; an explicit `RUST_TEST_THREADS` still keeps the two suites serial.
The shared lock files live under the user's runtime directory, then their cache directory, with a temporary-directory fallback, and need no cleanup after the last process holding a lock descriptor exits.
An older checkout without this rule can still run beside a new one until its current verification finishes; the rule takes effect for every run that contains it.
Every test must pass alone and inside the full run, on an idle or a loaded machine.
A test the change does not touch that fails only in the full run shows a defect in that test, its fixture or the product, such as a shared port, a process, a clock or a background record.
Post the failing test and its output on the task conversation, with which of the three it is when known, before running the gate again; a pass on the second run does not explain the first.
The [first such repairs](<design/reviews/Gate Failures Under Load.md>) record how each cause was reproduced.

## Isolated tests

Use temporary probes to reproduce an incident while fixing it. Before handoff, remove them and keep only checks that catch a distinct failure of a lasting user outcome.
Exercise the action and its result. A different layout or an extra control should be free to work. Keep checks for concrete harm such as lost drafts, duplicate sends or unauthorized changes.
Run the real entry point where its behavior is the claim. Otherwise, batch independent inputs and seed through the same authenticated server instead of launching a CLI process per setup action. Keep each input’s verdict independently observable.
In browser tests, the [workspace fixture](../web/tests/workspace-fixture.ts) starts the real server and registers only the sessions the test names. Keep `Fixture` for tests that control start, restart or shutdown themselves. Use its authenticated state read for setup and assertions; keep the CLI or login flow only where that interface is the behavior under test.
Record one-off reproductions and measurements in the review evidence.

Linux verification needs Bubblewrap and strace at their standard paths under `/usr/bin`, with permission to create unprivileged user and network namespaces and trace child processes.
Run `cargo xtask isolation-test` to check these prerequisites and the refusal of deliberate access to disposable operator files, clients and sockets.
A missing prerequisite stops verification.
On macOS, `cargo xtask verify` runs the same remaining local checks (Rust format, doctor, documentation, structural, Lean/TLA+, generated freshness, hooks, Clippy, web, Rust tests, Playwright and native observers) through the portable launcher. The portable launcher is a product-configuration injection contract, not an OS sandbox: it creates a private root, injects `HOME`, XDG config/data/state/cache/runtime and `TMPDIR`, clears operator settings, endpoints, terminal and lock variables, shadows installed `ac`/`overlord`/`tmux` on a guard `PATH`, exposes `node` and the real Playwright browser root, refuses to start without a checkout baseline and fails if the checkout snapshot changes during the command (including content changes to already-dirty tracked or untracked files). `cargo xtask isolated && target/isolated --portable COMMAND` selects the same mode for a diagnostic run on Linux.
The macOS scope names the deferred isolation proof (Bubblewrap read-only `/` and strace) and does not claim it passed; `tools/verification_scope.txt` is the single source for that scope text. Put that scope text in the gate observation. A failed or unavailable phase exits before the scope line is printed, so it cannot produce a passing scope. The OS isolation proof runs in Linux CI: the `rust` and `web` jobs install Bubblewrap and strace via `cargo xtask ci-isolation`; `cargo xtask ci-rust` runs the launcher refusal fixtures and the hosted Rust/observer suites and Playwright run through the same Linux launcher. The full local gate still runs inside the Linux namespace on a Linux host. Native macOS availability remains an observation for the worker host, not a claim made by the Linux tests.
CI also runs `cargo xtask non-linux-build`, which adds the `x86_64-apple-darwin` target and checks `tools/xtask` for it so platform-specific branches compile before a macOS worker runs them.

`cargo xtask verify` runs the hook tests, Cargo test binaries, native observer tests and Playwright through [the test launcher](../tools/isolated.rs).
Inside the namespace [a Rust helper](../tools/test-output.rs) sends both test streams to standard error and leaves standard output for the trace.
Use `cargo xtask rust-test --test workspace-command upgrade_test` after `cargo xtask formal` for a focused run or `cargo xtask isolated && target/isolated target/debug/ac --help` from the checkout root for a worker trial.
`cargo xtask test ...`, `cargo xtask hook-test` and `cargo xtask web-verify` use the same launcher for those tests.
The Rust test targets and hosted CI build [the landing fixture](../tools/landing-fixture.rs) and use the current [preparation code](../tools/prepare.rs) compiled into the runner.
Raw `cargo test`, `npm test` and arbitrary worker commands bypass the runner.
The hosted workflow installs the isolation prerequisites, runs the launcher refusal fixtures, and runs hosted suites through the same Linux launcher; its disposable runners still have no operator store, services or panes.
Compilation, proof and model tools, repository checks such as `ac docs check` and `ac company describe`, package tools and advisory downloads remain trusted host operations with their normal caches.

On Linux the launcher gives each suite private processes, loopback, temporary files and HOME, with no inherited service settings, terminal input, runtime sockets or operator home mount; it also closes the inherited verification lease descriptor above standard I/O before entering the sandbox so the lease stays outside the test boundary.
The portable launcher on other hosts injects product-owned paths into a private root instead of creating namespaces, requires a Git checkout baseline, refuses any checkout snapshot change (status, tracked diffs and untracked contents), and removes the private root. A syscall or raw network attempt through an absolute path is not detected there; that OS isolation proof is deferred to Linux CI. Portable mode uses the same guard:/usr/bin:/bin PATH as the Linux sandbox; tests resolve the checkout binary and fixtures explicitly.
The launcher rejects configured operator state that overlaps a test mount before it starts the test. Keep the store and settings outside the checkout and shared dependency directories.
It mounts the checkout and Git metadata read-only, hides worker files, and supplies browser packages and the browser cache read-only for web tests.
Only the Playwright results directory is writable on the host during those tests.
Use explicit fixture directories, ephemeral ports and the checkout binary in tests.
The launcher traces file, execution and connection attempts by descendants and fails on recognized operator paths, reserved service ports or installed client invocations even when a test ignores the error.
This diagnostic recognizes literal paths and ports and can miss indirect names.
Namespaces enforce isolation independently of those diagnostics.
Each [isolated command](../tools/isolated.rs#supervise) has a 20-minute deadline even if the traced process stops before reporting an exit.
After leader exit or trace closure the launcher allows at most three more seconds within that deadline, then kills only its own Bubblewrap child and allows three seconds to reap it.
A [timeout](<design/reviews/Stopped Test Sandbox.md>) fails verification and leaves tracer diagnostics on standard error.
The [investigation](<design/reviews/Test Isolation.md>) records the observed dependencies and probes.

## Versions

Prefer the newest stable releases of dependencies, toolchains and CI actions, including compatible major updates.
Check the upstream registry or release before choosing a version; familiarity and an older installed copy are not reasons to pin an older release.
Keep exact tool versions, lockfiles, archive checksums and action commit pins for reproducibility.
When a consumer requires an older release, record the concrete compatibility constraint and the condition for removing it; use prereleases only for a demonstrated need.
Rebuild proofs and qualify changed tool behavior before accepting an upgrade.

The web checker uses TypeScript 7 diagnostics through `svelte-check --tsgo`.
TypeScript 6 remains only for Svelte's compiler-API-dependent transformation and tooling; remove it when that integration supports TypeScript 7 directly.
The runner invokes the npm version pinned in `tools/xtask/pins.rs` through npm's standard package execution.
Install the Node version in `.node-version` with a version manager; an isolated invocation such as `n exec auto cargo xtask verify` can use it without changing another project's runtime.

## Commands

Use `ac docs --help`, `ac conversations --help`, `ac issues --help`, `ac journal --help`, and `ac workspace --help` for arguments, effects, exit status, and recovery instructions.
For example:

```sh
ac docs check docs
ac docs check --profile adr --json docs/adr
ac docs check --profile design docs/design
ac docs template design
ac docs graph --json docs crates/ac-cli/src
ac issues template design > /tmp/decision-draft.md
```

Choose a dedicated persistent `STORE` directory outside the source repository, such as `$HOME/.local/share/agent-company`.
`ac conversations import AGENT STORE LOG...` archives the logs of one agent CLI, `codex` or `claude`, into the same store.
`ac conversations migrate-sources STORE` reports how the archive's source bytes are stored and moves an older store to one container per log.
Conversation selection requires the provider's actual head and all referenced ancestors; imports alone preserve archives without selecting a head.
Issue commands require an authenticated `gh` and an explicit repository; retain each draft key when recovering its write.

The [live workspace](../web/Workspace.md) connects browser intake, a durable session inbox and delegated technical assessment; run `cargo xtask workspace-view` to build its SvelteKit assets.

## Phone tests on macOS

Run `cargo xtask webkit-phone` from the repository root with the pinned Node.js version, npm, rustup, and Xcode command line tools on PATH.
This separate macOS probe runs directly outside the Linux test launcher.
This refreshes the web dependencies, builds the local CLI and workspace, installs the matching Playwright WebKit and runs the `phone-*.spec.ts` suite against temporary stores.
The [Find probe](../web/tests/phone-find.spec.ts) prints the engine, touch targets and focus events and saves 390×844 screenshots under `target/web-test-results`.
Set `AC_SHOTS` to a different absolute directory per revision to keep those screenshots across runs.
Named inspection captures are off by default in hosted CI; images used by assertions or attached to an explicit result are still captured.

The WebKit run uses a fixture clipboard value for paste and skips the Chromium DevTools Protocol swipe step in the scroll test.
It still checks scripted scrolling, focus and simulated keyboard occlusion.
The default Chromium run retains the real clipboard API and swipe.
See the [WebKit observations](<design/reviews/Phone Find Focus.md>) for the limits of mobile emulation.

## Looking at the installed build

When the [installation check](Landing.md#install-the-held-merge) calls for broad visual coverage, main can photograph the installed build with this command so main sees the screens before the commander does.

```sh
ac workspace look "$HOME/.local/share/agent-company" "/tmp/look-$(date +%F)"
```

The command copies the store read-only to a disposable copy outside the store, serves the installed build (`STORE/runtime/current`) on a free loopback port, and captures level 0, repository zoom, goal whiteboard, a post-it, the file explorer and the company links index at 390x844 touch and 1280x800 (12 photographs) plus the machine-checkable product rules into the capture folder (`rules.json` and `rules.md`).
A failed rule on the candidate build fails the automatic pre-install comparison and `ac worker screens`; a manual `ac workspace look` prints the failures and keeps `rules.json` and `rules.md` beside the photographs.
Each screen defect class is a general property in `crates/ac-cli/src/workspace/look/rules.rs` with a revived-defect row in its test; a shortcut marks itself with `data-shortcut-for` and its target with `data-destination`. No shipped control carries the marker today, so the rule is exercised only by its revived-defect rows until a shortcut is added.
A class that no measurement can decide is a line of the [review lens](<../crates/ac-cli/src/workspace/landing/Landing Review Lens.md>), which workers apply to their own diff before reporting and the built-in landing provider sends verbatim when it reviews.
The service stays running and stored data is preserved.
SQLite may update reader marks in the shared WAL index (`journal.sqlite3-shm`).
[copy_store](../crates/ac-cli/src/workspace/look.rs#copy_store) copies the journal from one read snapshot pinned before the backup starts, so a writer that commits between backup steps cannot mix two states.
[look](../crates/ac-cli/src/workspace/look.rs#look) resolves `runtime/current` once and both serves and reads the key from that release, so an installation that switches the link during a capture does not mix two.
The [look](../crates/ac-cli/src/workspace/look.rs#look) capture refuses a folder inside the store; its nearest existing ancestor is resolved before anything is created, so an alias such as `/var` for `/private/var` or a linked parent cannot hide one.
Run it from the ac checkout after `cargo xtask web-bootstrap` (or set `AC_LOOK_WEB_DIR` to its `web` directory), since the capture script is `web/playwright.config.ts`.
The disposable server uses a private home and runtime directory to keep the caller's [reply routes and pending markers](<design/reviews/Capture Reply Routes.md>) intact.
An automatic queue comparison in [serve_and_capture](../crates/ac-cli/src/workspace/look.rs#serve_and_capture) keeps the service's standard error and its own rule and capture output quiet, as the browser driver's output is, so only the comparison report reaches its reader.

The [journal view](../web/Journal.md) renders persisted missions, tasks, reports and assessments; use `cargo xtask journal-view /path/to/store` after recording work.

The [structure view](../web/Structure.md) renders the company vocabulary as standalone HTML; `ac company --help` describes its read-only projection.

The [Cargo alias](../.cargo/config.toml) builds the [Rust runner](../tools/xtask/main.rs) from its own locked manifest under `target/xtask`.
It can regenerate files even when ac itself does not compile.
For a branch that still has the root Makefile, keep using its `make verify` and its own checkout hooks until you integrate the change.
After updating, run `cargo xtask verify`. In a linked worktree it [prepares dependencies](Landing.md#workers-already-running) before the Lean build.
Use [the installer](Landing.md#installation-and-recovery) for the live service.

Run `cargo xtask generate` after changing Lean contracts, `cargo xtask rules` to read the derived document rules, and `cargo xtask format-docs` after editing Markdown.
Use `cargo xtask docs-verify` for ordinary prose iteration; it checks document profiles, relations and awiki without rebuilding the browser or running unrelated models.
Consumed metadata and executable examples also require their affected checks.
The files profile limits each handwritten source file to 500 physical lines and refuses growth against the merge-base record read from git, with no committed baseline file to reconcile. Vendored code under `vendor/` is counted in totals but not length-enforced.
Verification prints physical line totals by category without gating those totals.
The same step refuses a change that adds or rewords an explanatory comment line; the [document contract](<../crates/ac-cli/src/docs/Document Contract.md>) says what it reads, and `ac docs check --profile files --lengths --base REV docs` names every file holding one that is new since REV.
Reuse passing evidence while its subject and assumptions remain unchanged, and run full verification once the integrated candidate is ready; further repairs require the affected checks again.
`cargo xtask test slots` runs one domain, a folder of `crates/ac-cli/src`: its Lean build, generated freshness, TLA+ models, and its Rust unit and process tests.
A nested domain is named by its path, as in `cargo xtask test workspace/duty`. Focused runs check TLA+ models directly in the selected folder’s `spec/`. Use `cargo xtask verify` for all nested models and shared helpers in `testing/`.
A process test runs with each folder enclosing its Cargo.toml `path`, and with the folder named like that file and the folders inside it. So `cargo xtask test workspace` also runs vault's, and the process tests under `workspace/command_test/` run with `workspace`, `workspace/command_test` or a folder inside it.
A path names what a file is: `generated.rs` and `spec/generated/` are emitted from the Lean model in `spec/` and never edited by hand.
`tests.rs` holds unit tests, and `command_test.rs` with its `command_test/` folder runs the built `ac` as a separate process.
A `model_tests.rs` compares hand-emitted Rust with a Lean evaluator and remains only in a domain that has not moved to [translated rules](<design/Proofs Replace Tests.md>).
`cargo xtask verify` checks proof builds, generated freshness, the bounded TLA+ models, Rust, document profiles and relations, awiki, structure, and the Svelte build and browser boundary.
Daily mutant runs run separately from per-change verification; only one separate run mutates each translated rule once and records survivors, as described in [Mutation Checking](<design/Mutation Checking.md>).
A deliberately broken variant of a TLA+ model is a config named `MODEL-VARIANT.cfg` beside it whose first line is `\* violates INVARIANT`.
`cargo xtask model-check` and `cargo xtask test DOMAIN` fail unless TLC reports that invariant violated for it, so an invariant that stops rejecting its variant fails the gate.
Full verification and focused tests check generated freshness once per Lean domain they build.
A spec lists its rules under `rust_module`, and the [translator](../crates/ac-cli/spec/Translate.lean) emits their Rust from the Lean definitions; it is not proved, so one test per spec, `every_translated_rule_matches_its_lean_definition_on_every_sample`, compares every translated rule with its definition over samples the spec's `cases` command enumerates.
A new rule is added to that list, not typed into an emitter, and needs no test of its own.
The translator has an arm only for what a converted rule uses, so a rule that needs another construct adds its arm in the same change.
`cargo xtask test DOMAIN` builds only the selected spec and runs the comparison in its module with its unit tests. Journal emits into workspace, so journal and folders without a dedicated Lean build keep every spec build, generated freshness check and comparison, and the provider table's `refines_lean` test. Full verification always runs every comparison.
The [workflow reuse comparison](<design/Workflow Reuse.md>) explains how the existing main can use these tools before lifecycle expansion.
The [roadmap](Roadmap.md) owns tools and product capabilities still to be integrated.

Use the [landing guide](Landing.md) for worker publication, review, main approval checks, merge and installation.

## Writing work

The prompts in `.github/ISSUE_TEMPLATE/` and `.github/PULL_REQUEST_TEMPLATE.md` connect intent, evidence, and consumer acceptance.
Scale detail to the decision; link existing rationale instead of repeating it.
The [admission adapter](<../crates/ac-cli/src/issues/Issue Contract.md>) checks writes made through ac; it does not prevent external GitHub edits.
The design template is generated with its checks; update the Lean source and run `cargo xtask generate`.
Start a design note under `docs/design` from `ac docs template design`; `ac docs check --profile design` requires its `profile: design` frontmatter and applies the same admission, as the [design template note](<design/Design Template.md>) explains.
A design first states the existing practice: how the legacy runtime or an existing tool already handles the problem and what is taken from it, or that none was found and where the author looked.
For this repository the legacy runtime at `~/.cache/ceal-orchestration` is the first place to look.
A design lists every decision, transition or selection it introduces or changes under Rule placement: decisions live in Lean, concurrency in TLA+, and Rust is generated from them.
Adding a handwritten decision, transition or selection requires the design to state why a model cannot hold it and which test remains; handwritten tests cover only the boundaries proofs cannot reach.
A design also names the smaller alternative that was tried or considered and why it was dropped.
Use `.agents/skills/critique/SKILL.md` at consequential design, specification and shipment boundaries.
Keep the exact reviewed subject, independent context, delivered verdict, unread scope and parent disposition with the owning decision or PR; a worker keeps them as review records on its task, which the report card reads for the reported commit.
Recheck the candidate revision immediately before merging; review of an earlier proposal is not approval of changed content.
This is the current operational review protocol; it does not claim GitHub branch protection or a trusted automatic review-attestation service.

## Decisions API adapter

`ac_cli::decisions` is the shared client for OpenAI Decisions API (`POST /v1/decisions`, model `gpt-6-luna`). Its interface is:

- constants `SLUG = "ac"`, `DESTINATION = "decisions"`, `KEY_NAME = "OPENAI_API_KEY"`, `MODEL = "gpt-6-luna"`, `DEFAULT_ENDPOINT`, `INPUT_LIMIT = 32768`.
- `pub fn evaluate(input: &serde_json::Value, oldest: &str, questions: &[serde_json::Value]) -> Result<serde_json::Value>`: sends `{"model":"gpt-6-luna","input":input,"questions":questions}` and returns the OpenAI response JSON (`answers`, `usage`). `input` serializes to at most 32 KiB; 1 to 400 questions.
- `pub fn predicate(input: &serde_json::Value, oldest: &str, name: &str, instructions: &str) -> Result<f64>`: one predicate question; returns its probability 0..1 and fails on refusal/missing answer.

Sending is off until the [switch file](../crates/ac-cli/src/decisions/Contract.md) is written, and `oldest` is the RFC 3339 time of the oldest text in `input`; text from before the switch is refused.

The key is read at call time from the local vault (`HOME`): slug `ac`, destination `decisions`, setting `OPENAI_API_KEY`; it is never logged or returned. Every `evaluate` and `predicate` request crosses `guard_body` after encoding and immediately before the POST; `screen` checks the whole input before callers truncate it, `withheld` identifies a vault-boundary refusal, and the inventory guard refuses when any vault value cannot be checked. The endpoint is fixed at `https://api.openai.com/v1/decisions` in every build; only test harness code installs a loopback receiver, as the [adapter contract](../crates/ac-cli/src/decisions/Contract.md) states; requests time out after 1200 ms. Errors are constant labels, never request content or key.

Official Decisions guide (2026-12-19): uncached input costs $0.10 per 1M tokens, output tokens are not charged, and prompt caching gives discounted input pricing. The 32 KiB cap bounds a typical judgment at about 8k tokens ($0.00082 uncached; the byte-wise upper bound is 32,768 tokens = $0.0033 if every byte were a token, and 32 KiB cannot exceed that); while on, the main Stop hook calls at most one predicate per distinct main text and records the chosen threshold (0.25) and measured 20-case evaluation (10,329 input tokens, $0.001033 total) in `crates/ac-cli/src/workspace/fixtures/commander_action_cases.json`.

## Implementation language

Keep Python out of tracked programs, including embedded test doubles, build steps and maintenance scripts. Use the shared Rust [process fixture](../tools/landing-fixture.rs) for tests that need a real executable.

Run `ac docs sources` at the checkout root to check the [language decision](Decisions.md#implementation-language).
Both `cargo xtask verify` and the full-history CI documentation job run it through `cargo xtask docs-verify`.
The [Lean rule](../crates/ac-cli/src/docs/spec/Contract.lean) limits each path to the lower of its two measured historical counts.
The [scanner](../crates/ac-cli/src/docs/sources.rs) reads Git blobs in batches for HEAD and the pull request base or push predecessor.
Locally it uses the merge base with `origin/main`, using the first parent on main.
Missing history fails the check. Removing a violation in HEAD prevents a local edit from restoring it.
The separate public disclosure check still requires its exact exceptions.

The scanner reads tracked and nonignored untracked files, including executable modes, shebangs and unknown file types.
It counts whole scripts, Make files and SQL files by path, and recognizes workflow steps, package scripts, hook and unit commands, literal interpreter calls and script fixtures embedded in Rust.
Repository workflows and composite actions invoke the Rust runner directly through `cargo xtask`.
Only `ci-plan`, `ci-test`, `ci-aggregate` and `ci-record` may use `cargo xtask-meta`, which builds the same runner without its TLS client feature or debug information.
GitHub requests in those commands still use `gh`.
The two executable Git hooks dispatch directly to Cargo.
Formal specifications and their checked outputs feed the existing generation checks.
Svelte components, their referenced TypeScript, route and build entry points are separate from standalone Node tools and browser tests.
The Svelte renderer `web/render.ts` keeps that exemption only while it starts no process.
Only the root [install.sh](../install.sh) is eligible for the installation shell exception.
Review changes within existing files, dynamic commands and imports for intent.
Static recognition cannot prove what a computed command will execute or inspect hooks and private jobs outside the checkout.
The same comparison covers vendored Overlord files.

## Working

Before asking the commander, make the observation yourself: read the log, run the command, build, or start the session; ask only for a decision reserved to them.
Read the commander's original statements, not a summary of them, before acting on what they asked.
`ac conversations statements STORE SESSION` prints them from the conversation archive and first catches up every source log the local prompt hook recorded for that session, as the workspace also does when Recent needs a main's log, so explicit `ac conversations import AGENT` is no longer required for captured sessions. `--status` reports freshness (`read_through`, `captured_later`, sources, unread reasons), and any missing, partial or unmatched coverage is reported unknown rather than as no speech; manual import remains available for sessions the hook did not capture.
Pieces of work that share no files run at the same time, each delegated into its own work slot; sequence only what touches the same files, and say which.
The session that delegates reads the result, has it reviewed at a consequential boundary, and owns its merge.
A piece of work ends with what it left behind removed: its slot released, its branch deleted locally and on the remote after merge, its temporary files purged, and anything deliberately kept named in the report.

## Disk

Nothing this repository does may grow a disk without a bound that it enforces itself.
Tests use temporary directories that are removed when they end.
Work that needs its own copy of a repository, such as a review, a probe or an implementation, claims a [work slot](<../crates/ac-cli/src/slots/Slot Contract.md>) with `ac slot claim` and releases it when done; it does not copy the repository or add a worktree elsewhere.
A claim lasts until `ac slot release TOKEN`; when no slot is free, `ac slot list` shows each holder and its token, and a clean slot whose holder has stopped can be released by anyone.
A clean tree is also the normal state of work waiting for review, so confirm with the holder or its delegator before releasing another's claim.
A slot's `scratch` folder holds its temporary stores, and the next claim empties it.
In a slot, `cargo xtask web-share` links packages from the main checkout when its installed manifest and lockfile both match the slot.
Run `cargo xtask web-bootstrap` once in the primary checkout if its earlier install recorded only the lockfile.
Browser preparation uses the Playwright already installed by the lockfile; it does not fetch a fallback Playwright package.
The `web-bootstrap` target records the lockfile in `node_modules/.ac-lock` after installation.
When that evidence is missing or stale, the slot installs its own dependencies.
Never link `web/node_modules` itself: SvelteKit writes a checkout's generated configuration and types into `web/node_modules/$app`, so through such a link the Svelte check resolves imports against the other checkout's sources, and the web targets refuse it.
In a slot, `cargo xtask tools-share` links the primary checkout’s `.tools/bin` and `.tools/lib` under the slot’s own `.tools`, preserving either directory if it is private.
Never link `.tools` itself: a hook build writes its generation there and selects it, so through such a link a slot's `cargo xtask verify` replaces the main checkout's hook with its branch's, and the hook build and `cargo xtask doctor` refuse it.
Other temporary files go under one `mktemp -d` directory that is purged before the work is reported.
The hook build bounds its generations and the build directory, `ac workspace upgrade` bounds releases and backups, and the slot count and a size limit applied at release bound working copies and the build output inside each.
Conversation imports keep [one copy of each provider log](<../crates/ac-cli/src/conversations/Conversation Contract.md#stored-sources>) and append only its new bytes, so the archive grows with the logs and not with the number of imports; a rewritten log adds one more copy.
A store from before that holds one file per import until `ac conversations migrate-sources STORE --apply` and then `--drop-originals` are run.
When adding anything that writes repeatedly, such as a log, a generation, a backup or a cache, add its bound in the same change.
Evidence bytes, such as a reviewed source archive, a build output or a capture, go in the workspace store's `evidence` folder and never under `docs`.
`cargo xtask docs-verify` runs `ac docs check --profile files docs`, which refuses any archive and any file over 100 KiB there.

## Structural review

Nose's [configuration](../nose.toml) selects syntax and semantic comparison and identifies generated Rust sources.
Nose is advisory only: `cargo xtask structural` prints the full-surface report (`nose query crates all`) for the reviewer and never fails on findings, since 2026-12-11 (commander, terminal: "아 그래 목록을 어떻게든 아예 없앴었군. 주석은 어노테이션만 하고.", "즉 nose는 차단 사유가 아니게 하고 리뷰 잘 한다.").
The former `nose.ignore.json` exception list held line-position hashes (`family_id`) that had to be rewritten whenever lines moved and conflicted on merge, with 8 of 14 entries already pointing at nothing, so both it and the empty `nose-baseline.json` were removed; ceal retired its blocking duplicate gate the same way (`2f85ee3888`, ceal `docs/implementation-quality-gates.md`: "Source copy detection no longer blocks lint or pre-push").
Repeated source bodies alone do not establish one semantic owner: the reviewer judges sharing from the diff and semantics, and any retention rationale is recorded as a review annotation rather than a tracked list; use the selected executable with `query crates 'all' id=ID full` to open one finding's source comparison.
Local installation and verification require the approved private Nose at `~/.cargo/bin/nose` and its independently approved SHA-256 alone in `~/.config/agent-company/nose.sha256`. Obtain the approved build and digest independently; do not derive approval from an arbitrary executable. Missing or mismatched preparation stops the local command. Hosted CI skips Nose and reports that the local gate covers it.
Bootstrap and doctor require that executable and pin. Structural checks use it directly, even when a checkout already contains another version.
A missing or mismatched executable, or one the current user cannot execute, stops the check. Findings remain advisory.
Cargo-shear checks dependency declarations without rewriting them; it does not establish architecture boundaries between future crates.
Cargo-deny checks the locked dependency graph with all features enabled against RustSec advisories and the declared registry/Git sources; a failed fetch is not a passing advisory check.
The web lint command adds Oxlint correctness checks and rev-dep cycle, unresolved-import and source-to-test/build boundary checks.
Run it through `cargo xtask web-verify`, which first produces the generated company input and Svelte build.
The [qualification record](<design/Development Tool Qualification.md>) owns deliberate failure evidence, coverage limits and deferred tools.

Codex and Claude Code sessions in this checkout share one context hook, configured in `.codex/hooks.json` and `.claude/settings.json`.
It retains submitted prompt text in the local user state directory, reads recent inputs from the session's own provider source after compaction or resume, and gives a new session the latest other session captured in this checkout from either CLI.
The installed `ac conversations launch AGENT` finds the nearest Git checkout or the Claude project directory.
The `pending` entry exits before verification unless the event names a session with a marker.
The [Rust launcher](../crates/ac-cli/src/conversations/launcher.rs) passes the agent's registry name to `ac conversations context-hook AGENT`, and the adapter crate turns the CLI's event into the one shape the hook reads.
Since that revision the hook shows a row exactly when an import would archive it, which changed four things in its recovery text.
A Claude Code prompt that a person queued while a turn ran is shown as a source input and no longer counted as unmatched.
A Claude Code API error row is no longer shown as the last assistant message.
A Codex analysis-channel or analysis-phase message is no longer shown as the last assistant message.
A Claude Code sidechain row among the main thread's ancestors is no longer shown.
A generation lists the source files it was built from, so one built before the hook moved behind the adapter contract reports stale until `cargo xtask context-hook-build` runs; rebuild every pinned generation after that revision.
A linked worktree without a local hook selection can use the primary checkout’s verified generation after Git’s registration points back to that worktree. The hook still compares sources and records inputs in the linked worktree. A broken local selection requires a rebuild.
Run `cargo xtask context-hook-build` after changes to the CLI; bootstrap and `cargo xtask verify` also refresh the hook generation under `.tools/context-generations`, which survives `cargo clean`.
On Linux, builds serialize with `flock` and atomically select one generation.
A build keeps the three newest generations, turns each older one into a link to the selected generation so that a path a session cites keeps running, and removes all but the thirty newest of those links.
The hook verifies the selected executable before running it, hashing it once and again only when its size, time or inode differs from the record in `.tools/context-verified`; while sources differ, it uses a compatible last verified executable for prompt capture and labeled recovery, and reports the stale state until rebuilt. Fault notices are remembered per hook-event session, provider and checkout, so one session's warning does not silence another's first warning, and ending a session removes its runtime fault state.
Whether the sources match that build is remembered per checkout under `.tools/context-sources`: while every source file's size, inode, modification time and change time stand still, the hook does not hash them again, and a changed stamp hashes them once more.
An absent or unverified executable is not run, and the hook reports that capture may be incomplete without blocking user input.
A hook that fails while running is reported the same way in both CLIs.
Before building, it drops the crate's accumulated build output once `target/debug` passes six gibibytes.
On the first switch from the shell hooks, main should stage `cargo xtask install` from the candidate checkout and check `ac conversations --help` in both CLI environments before updating the active checkout.
Keep the previous checkout and binary available for rollback.
Finish or pause sessions that cached the old commands before removing the old paths, run `cargo xtask context-hook-build` in each updated checkout and reload both CLIs.
The project hooks must be trusted in Codex before they run, and again after `.codex/hooks.json` changes; Claude Code loads the project hooks of a trusted workspace when a session starts.
A session of either CLI that was already running may need to be restarted or resumed to load a changed hook configuration.
Confirm a test submission is present in `ac conversations inputs SESSION` for each CLI.
For rollback restore the earlier checkout, its installed binary and generation together, then repeat trust and reload.
The hook store only covers submissions captured after activation, not all historical input.
The compact hook reads at most the last 8 MiB of the observed rollout and compares at most 12 retained inputs; the source may refer to an ancestor after a prompt edit.
It reports gaps and does not inject unmatched stored text as current instructions.
Use `ac conversations inputs SESSION [AFTER_ID]` to inspect captured excerpts and follow the returned cursor; each page leaves selected membership unknown.
Read a complete entry with `ac conversations input SESSION ID [OFFSET]` and follow `next_offset_chars`.
This input log does not replace the conversation archive's explicit snapshot import or selection.
