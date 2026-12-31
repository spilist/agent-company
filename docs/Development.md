Set up a checkout to change ac, check your change, look at the result and leave nothing behind.

| You want to | Go to |
|---|---|
| Prepare a checkout | [Checkout setup](#setup) |
| Know which check to run | [Verify a change](#verify-a-change) |
| Understand a failure | [When a check fails](#when-a-check-fails) |
| See the product | [Looking at the installed build](#looking-at-the-installed-build) |
| Use ac without changing it | [Install](Install.md) |
| Publish, merge or install a change | [Landing](Landing.md) |

`ac --help` and `ac COMMAND --help` own each command's arguments, effects and recovery.
The contracts beside the code own its rules.

## Setup

You need:

- rustup.
- Install the Node version in `.node-version` with a version manager; an isolated invocation such as `n exec auto cargo xtask verify` can use it without changing another project's runtime.
- [pnpm](https://pnpm.io/installation), found on the same `PATH` as Node. `package.json` pins its version, which pnpm or Corepack fetches by itself.
- tar, gzip and Java 11 or newer.
- On Linux, `flock`.
- Linux verification needs `/usr/bin/bwrap` with permission to create unprivileged user and network namespaces.
- Local installation and verification require the approved private Nose at `~/.cargo/bin/nose` and its independently approved SHA-256 alone in `~/.config/agent-company/nose.sha256`. Obtain both independently; never derive the digest from the executable you happen to have.

Then, in the primary checkout:

```sh
cargo xtask bootstrap
cargo xtask verify
cargo xtask install
```

`bootstrap` installs the pinned tools, web packages, browser, Git hooks and context hook.
`cargo xtask install` uses Cargo's standard installation directory, normally `~/.cargo/bin`; ensure it is on `PATH`.
Run it again after updating the checkout, or use `cargo xtask install /chosen/directory` to install under that directory's `bin`.
Neither touches the live service, which [the installer](Landing.md#installation-and-recovery) upgrades.

The hooks protect the root `AGENTS.md` and check outgoing history before a push.
Run `cargo xtask hooks` to install them separately.
Git's `--no-verify` skips them, so they do not prove what was pushed.

If `core.hooksPath` already names another folder, `bootstrap` stops there.
Add both hooks, `.githooks/pre-commit` and `.githooks/pre-push`, to that folder yourself, then run the remaining steps:

```sh
cargo xtask bootstrap-tools
cargo xtask web-bootstrap
cargo xtask web-browser
cargo xtask context-hook-build
```

A [work slot](#disk) needs no bootstrap: `cargo xtask verify` links tools from the primary checkout and installs packages from the shared pnpm store.
To run any other check first in a new slot, run `cargo xtask tools-share`, and also `cargo xtask web-bootstrap` before `web-lint`, `web-checks`, `web-verify` or `suites`.

### Overlord

`cargo xtask install-overlord PREFIX` builds the daemon with its dashboard and writes only `PREFIX/bin/overlord`.
Omitting the argument uses `PREFIX` or defaults to `~/.local`.
For an existing service, use a staging prefix and the [handoff procedure](<design/reviews/Native Worker Observations.md#installed-source-and-upgrade>).
Neither `cargo xtask install` nor `./install.sh` restarts Overlord.

The optional voice proxy expects your own transcription service at `http://127.0.0.1:7379` or `OVERLORD_VOICE_URL`.

## Verify a change

Run the affected checks while you work, and the full gate once on the final candidate.
After a repair, run the affected checks again.

| You changed | Run |
|---|---|
| Markdown | `cargo xtask format-docs`, then `cargo xtask docs-verify` |
| One domain under `crates/*/src` | `cargo xtask test DOMAIN`, such as `slots` or `threads/duty` |
| A Lean contract | `cargo xtask generate`, then `cargo xtask test DOMAIN` |
| A TLA+ model | `cargo xtask model-check` |
| How a screen looks | Its area in the [design atlas](<design/Workspace Visual Language.md>) at desktop and phone width |
| Web code | `cargo xtask web-verify`; `cargo xtask web-lint` for style and notices only |
| One Rust test | `cargo xtask formal` once, then `cargo xtask rust-test --test TARGET NAME` or `--lib NAME` |
| Overlord or a native observer | `cargo xtask worker-observers` |
| The runner or CI plan | `cargo xtask-meta ci-test` |
| A program or test double under `tools/` | `cargo xtask tool-tests` |
| Anything, before handing it off | `cargo xtask verify` |

- `TARGET` is a test name in `crates/ac-cli/Cargo.toml`, such as `workspace-command`. A name found in no test still exits 0.
- Run `cargo xtask suites NAME...` for the checks whose name holds one of the given texts, such as `cargo xtask suites theme.spec seat_loop`.
  It requires Linux; elsewhere run `cargo xtask verify`.
- `test DOMAIN` checks proofs, generated files, models and Rust tests of that domain, but not models in nested folders.
- Use `cargo xtask verify` for all nested models and shared helpers in `testing/`.
- `verify` returns at once when the same clean tree already passed in the same checkout and environment. `AC_VERIFY_NO_REUSE=1` forces every check.
- On Linux, full runs of one account take turns on CPU lanes. A run without a free lane waits and says so.
- On macOS, `verify` leaves the isolation proof to Linux CI. Put the scope line it prints in the gate observation.
- Use `cargo xtask` for tests. Raw `cargo test`, `pnpm test` and arbitrary worker commands bypass the runner and its isolation.

The [verification contract](<../tools/xtask/Verification Contract.md>) owns what each run may skip, reuse or share, and how CI divides the work.

### When a check fails

Every test must pass alone and in the full run, on an idle or a loaded machine.
A test your change does not touch that fails only in the full run shows a defect in the test, its fixture or the product.
Post the test and its output on the task conversation, with which of the three it is when you know, before running the gate again.
A pass on the second run does not explain the first.

### Source rules

- Product code has ten layers: base, docs, sessions, journal, threads, delivery, board, worker, landing, application. Each uses only those before it. `crates/ac-agents` is base, `crates/ac-docs` is docs, `crates/ac-sessions` is sessions, `crates/ac-journal` is journal, `crates/ac-threads` is threads, `crates/ac-delivery` is delivery, `crates/ac-board` is board, `crates/ac-worker` is worker, `crates/ac-landing` is landing and `crates/ac-cli` is application, so the compiler refuses a wrong reference.
- `crates/ac-threads/src/threads/commands.rs` holds the steps of every request: replay, open, ask, admit, run, record. Each step from ask takes what the step before made, so an opened request runs and is recorded at most once, and only after admission.
  `run` carries out the command and settles it. It calls the function the application hands it only for the commands threads names as needing something above, so the application cannot replace the result of any other command.
  A command whose guard or part lives above threads is refused there by name and carried out by the application. A new command does not compile until it is placed in one of the two lists.
  A test that needs only conversations uses the store in `commands/tests.rs`, without a server.
- A handwritten Rust, Lean or web source file has at most 500 lines, or no more than it had at the merge base.
- A change adds or rewords no explanatory comment. Put the reason in the contract beside the code. The [document contract](<../crates/ac-docs/src/docs/Document Contract.md>) says what is read.
- `generated.rs` and `spec/generated/` come from Lean and are never edited by hand.
- One comparison per spec covers every translated rule in its `rust_module` list.
- A new rule is added to that list, not typed into an emitter, and needs no test of its own.
- A model's broken variant is `MODEL-VARIANT.cfg` beside it, whose first line is `\* violates INVARIANT`. The check fails unless that invariant is violated.

`tests.rs` holds unit tests; `command_test.rs` and its folder run the built `ac` as a process.
[Daily mutation checks](<design/Mutation Checking.md>) run apart from `verify`.

## Isolated tests

Write a test for a failure that would harm a lasting user outcome, such as a lost draft, a duplicate send or an unauthorized change.

- Exercise the action and its result. A different layout or an extra control should not break a test.
- Use the real entry point where its behavior is the claim. Otherwise set up through one authenticated server instead of a process per step.
  Keep each input’s verdict independently observable.
- In browser tests, use the [workspace fixture](../web/tests/workspace-fixture.ts). Keep `Fixture` for tests that start, restart or stop the server themselves.
  Use its authenticated state read for setup and assertions; keep the CLI or login flow only where that interface is the behavior under test.
- Tests use temporary directories that are removed when they end.
  Use free ports and the checkout's binary.
  Tests may contact only panes they start.
- A link that a test runs keeps the utility's basename, because the uutils of hosted Ubuntu 26.04 rejects a mismatched invoked name.
  Use `/usr/bin/true` and `/usr/bin/false`, because macOS lacks them in `/bin`.
  A fake under another name that only has to succeed is a small executable stub, not such a link.
  A freshly written stub can fail with ETXTBSY, so where that matters run an existing shell on a data file.
- In macOS WebKit a catch-all Playwright route made diagrams fall back to source, so intercept only the fixture's origin.
- A fixture server with a nonblocking listener should not assume that accepted streams are blocking on macOS.
- `a_listener_lost_after_idle_before_the_post_leaves_input_pending_for_reconnect` can fail with no delivery regression, when its thread stalls past the product's two-second read limit before answering or another test takes the released port before it binds again.
- Remove temporary probes before handoff. Record one-off reproductions and measurements in the review evidence.

The [launcher](../tools/isolated.rs) gives each suite on Linux private processes, network, home and temporary files, and a read-only checkout.
It fails a test that reaches for recognized operator files, clients or service ports, and can miss indirect names.

Elsewhere it is not a sandbox: a syscall or raw network attempt through an absolute path is not detected.
Native macOS availability remains an observation for the worker host, not a claim made by the Linux tests.
Keep the store and settings outside the checkout and shared dependency directories, because an overlap stops the run.

`cargo xtask isolation-test` checks the prerequisites.
For a trial of the built CLI, run `cargo build --locked --bin ac && cargo xtask isolated && target/isolated target/debug/ac --help`.

## Phone tests on macOS

Run `cargo xtask webkit-phone` to check the phone pages in WebKit.
This refreshes the web dependencies, builds the local CLI and workspace, installs the matching Playwright WebKit and runs the `phone-*.spec.ts` suite against temporary stores.

It needs Node.js, pnpm, rustup and the Xcode command line tools, and runs outside the test launcher.
Screenshots go to `target/web-test-results`.
Set `AC_SHOTS` to a different absolute directory per revision to keep those screenshots across runs.
Named inspection captures are off by default in hosted CI; images used by assertions or attached to an explicit result are still captured.

The run replaces the clipboard with a fixture and skips the swipe step, which the default Chromium run covers.
The checkout file endpoint refuses on macOS, so there the [test fixture](../web/tests/workspace-fixture.ts) supplies HTML only for the selected file’s exact request.

## Looking at the installed build

Photograph the installed build from the ac checkout, after `cargo xtask web-bootstrap`:

```sh
ac workspace look "$HOME/.local/share/agent-company" "/tmp/look-$(date +%F)"
```

It serves a disposable copy of the store and saves six views at phone and desktop width, with `rules.json` and `rules.md`.
The service keeps running and stored data stays as it is.
The output folder must be outside the store.
Set `AC_LOOK_WEB_DIR` to use another checkout's `web` folder for the capture script.

A failed screen rule stops the automatic comparison before installation; a manual look only prints it.
Each screen defect class is a general property in `crates/ac-landing/src/look/rules.rs` with a revived-defect row in its test; a shortcut marks itself with `data-shortcut-for` and its target with `data-destination`.
No shipped control carries the marker today, so the rule is exercised only by its revived-defect rows until a shortcut is added.
A defect no measurement can decide goes in the [review lens](<../crates/ac-landing/src/landing/Landing Review Lens.md>).

To see your own change, build its page with `cargo xtask workspace-view` and [serve it](../web/Workspace.md#run-locally) with a temporary store.

## Versions

- Prefer the newest stable releases of dependencies, toolchains and CI actions, including compatible major updates.
- Check the upstream registry or release before choosing a version; familiarity and an older installed copy are not reasons to pin an older release.
- Pin exact versions, lockfiles, checksums and action commits.
- When something needs an older release, record the constraint and what would remove it. Use a prerelease only for a demonstrated need.
- Rebuild proofs and check changed tool behavior before accepting an upgrade.

TypeScript 6 stays only for Svelte tooling that depends on its compiler API; the checks use TypeScript 7.
Remove version 6 when that tooling supports 7.

## Writing work

Scale detail to the decision, and link a reason instead of repeating it.
The [issue contract](<../crates/ac-docs/src/issues/Issue Contract.md>) checks drafts written through ac.

The design template is generated with its checks; update the Lean source and run `cargo xtask generate`.
Start a design with `ac docs template design` and check it with `ac docs check --profile design docs/design`.
A design states:

1. The existing practice: how the legacy runtime in `~/.cache/ceal-orchestration` or another tool handles the problem, or where you looked without finding one.
   For this repository the legacy runtime at `~/.cache/ceal-orchestration` is the first place to look.
2. The smaller alternative that was tried or considered, and why it was dropped.
3. Under Rule placement, every decision, transition or selection it adds or changes. Decisions live in Lean and concurrency in TLA+.
4. For any such rule written by hand, why a model cannot hold it and which test remains; handwritten tests cover only the boundaries proofs cannot reach.

Use the critique skill in `.agents/skills/critique` before a consequential design, specification or shipment.
Keep the exact reviewed subject, independent context, delivered verdict, unread scope and parent disposition with the owning decision or PR; a worker keeps them as review records on its task, which the report card reads for the reported commit.

Approval of an earlier revision does not cover changed content, so recheck the candidate just before merging.
This is the current operational review protocol; it does not claim GitHub branch protection or a trusted automatic review-attestation service.

## Implementation language

Tracked programs are Rust, under the [language decision](Decisions.md#implementation-language).
That includes test doubles, build steps and maintenance scripts.
Use the shared [process fixture](../tools/landing-fixture.rs) when a test needs a real executable.

`ac docs sources` refuses growth in any other language, and `cargo xtask docs-verify` runs it.
Review changes within existing files, dynamic commands and imports for intent.
Static recognition cannot prove what a computed command will execute or inspect hooks and private jobs outside the checkout.
The [document contract](<../crates/ac-docs/src/docs/Document Contract.md#implementation-language>) owns what it reads and exempts.

## Working

- Before asking the commander, observe it yourself: read the log, run the command, build or start the session. Ask only for a decision reserved to them.
- Read the commander's original words before acting on them. `ac conversations statements STORE SESSION` prints them.
  `--status` reports freshness (`read_through`, `captured_later`, sources, unread reasons), and any missing, partial or unmatched coverage is reported unknown rather than as no speech; manual import remains available for sessions the hook did not capture.
- Run pieces that share no files at the same time, each in its own slot. Put in sequence only what touches the same files, and say which.
- Whoever delegates reads the result, has it reviewed at a consequential boundary and owns its merge.
- Finish by removing what the work left: release the slot, delete the merged branch locally and remotely, and purge temporary files. Name anything you keep in the report.

Keep polling in tools, and invoke a model for a changed condition or decision.

## Disk

Nothing here may grow a disk without a bound it enforces itself.
When you add something that writes repeatedly, such as a log, backup or cache, add its bound in the same change.

- Work that needs its own copy claims a [slot](<../crates/ac-sessions/src/slots/Slot Contract.md>) with `ac slot claim` and frees it with `ac slot release TOKEN`. Do not copy the repository or add a worktree elsewhere.
- Anyone may release a stopped holder's clean slot, but a clean tree also looks like work waiting for review. Confirm with the holder or its delegator first.
- To measure or test against real data, run `ac workspace copy STORE -- COMMAND`. It gives the command a private copy without keys and removes it afterwards. Never copy a store by hand.
- Put other temporary files in the slot's `scratch` folder or under one `mktemp -d` folder, and purge the latter before reporting.
- Never link `.tools` whole from another checkout: it holds files that checkout writes. `cargo xtask tools-share` links the safe parts.
- Never link `node_modules` from another checkout, and never edit a file inside a package: pnpm hard-links package files, so an edit reaches every checkout.
- Keep evidence bytes in the workspace store's `evidence` folder, never under `docs`.

`web` and `vendor/overlord` are one pnpm workspace with one lock file, `pnpm-lock.yaml`.
`cargo xtask web-bootstrap` installs both, takes under a second once the store holds the packages, and replaces a tree that npm or an older slot left. An Overlord build installs only its own packages.
A slot still on a revision that used npm may link to the primary checkout's packages, so do not run `bootstrap` or `web-bootstrap` there until those slots have moved on.
Run `pnpm store prune` to drop package versions that no checkout uses.

## Structural review

`cargo xtask structural` runs these checks:

| Tool | Effect |
|---|---|
| Nose, under [its configuration](../nose.toml) | Lists repeated code for the reviewer. Findings never fail the check; a missing or mismatched Nose does. |
| Cargo-shear | Fails on unused or misplaced dependencies. |
| Cargo-deny | Fails on advisories and undeclared sources. A failed fetch is not a pass. It neither audits all source code nor sets a license policy. Keep `--all-features`, because with default features it passed an optional dependency that had an advisory. |

Cargo-shear checks dependency declarations without rewriting them; it does not establish architecture boundaries.

Deferred tools, and when to reconsider each:

- tsrs: on a stable release, after qualifying Svelte integration and diagnostic compatibility on owned files.
- cargo-gc: optional for disk pressure in long-lived targets. Its eviction saved 27% but made returning to the oldest configuration expensive.
- Anneal: when a contained run can reuse the Lean specification directly and retire an existing check with equivalent coverage.

Repeated source bodies alone do not establish one semantic owner: the reviewer judges sharing from the diff and semantics, and any retention rationale is recorded as a review annotation rather than a tracked list; use the selected executable with `query crates 'all' id=ID full` to open one finding's source comparison.

No two Rust files may use each other, directly or through other files, in the product or in `tools`.
`cargo xtask cycles` refuses every such loop and prints one use for each pair of files in it; there is no exception list.
Move what both files need to a file below them.
The check reads the index of the pinned rust-analyzer, so it covers code for other systems and tests that share a file with product code.
It cannot see a path written inside a `macro_rules!` body, or a module that is only re-exported under another name.
The same index refuses product code that locks a `File` directly: `FileLock` also releases the lock when a child process still holds a copy of the descriptor.

A further web check covers correctness lint, import cycles, unresolved imports and forbidden imports between source, tests and build files.
Run it through `cargo xtask web-verify`, which first produces the generated company input and Svelte build.
Its lint reads only script blocks, so the Svelte, TypeScript and accessibility checks stay necessary.
Its import graph leaves out references made only in markup, and styles.
It excuses SvelteKit modules by [exact name and file](../web/.rev-dep.config.json). Never excuse all of `$app/*`.

## Context hook

Codex and Claude Code sessions in this checkout share a hook that records submitted prompts and restores context after compaction, resume or a new session.
The [conversation contract](<../crates/ac-sessions/src/conversations/Conversation Contract.md#context-hook-recovery>) owns what it shows.

- `cargo xtask context-hook-build` rebuilds it after a CLI change; `verify` and `bootstrap` do so too.
- Until rebuilt, a stale hook still records prompts with its last verified build and says so. An unverified build is not run, and the hook warns that capture may be incomplete.
- The project hooks must be trusted in Codex before they run, and again after `.codex/hooks.json` changes; Claude Code loads the project hooks of a trusted workspace when a session starts.
- Restart or resume a running session to load a changed hook.
- Finish or pause sessions that cached the old commands before removing the old paths, run `cargo xtask context-hook-build` in each updated checkout and reload both CLIs.
- Confirm a test submission is present in `ac conversations inputs SESSION` for each CLI.
- Read a complete entry with `ac conversations input SESSION ID [OFFSET]` and follow `next_offset_chars`.

Keep the previous checkout and binary available for rollback.
To go back, restore the earlier checkout, its installed `ac` and its hook build together, then trust and reload the hooks.
