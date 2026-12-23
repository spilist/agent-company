What a verification run may skip, reuse or share, and how CI divides it.

[Development](../../docs/Development.md#verify-a-change) says which command to run; this page serves whoever changes the runner.
A change or earlier result that cannot be read selects the full checks.
A pull request whose merge commit has unexpected parents fails the plan instead.

## Documentation-only scope

A change runs only the documentation and structural checks when [every changed path](docscope.rs#document_path) meets all of these:

- It is not hidden, lies directly in `docs/design/reviews/` and ends in `.md`, `.yaml` or `.yml`, but not in `.spec.md`, `.fixture.md` or `.test.md`.
- No tracked file names that path literally. A local run searches both the branch head and `origin/main`.
- For a local run, the tree is clean.

Decision records, agent prompts, reviewer settings and workflow files always run in full, and so does an empty change.
A program that reads review records must first take its inputs out of this scope.

## Browser tests

[playwright_scope](ci.rs#playwright_scope) chooses the specs for local runs and pull requests alike:

| Changed files | Specs |
|---|---|
| Only Lean sources, their toolchain or review Markdown | None |
| Anything else except the spec edits below, or an unreadable difference | All |

Editing existing or adding new top-level `web/tests/*.spec.ts` files with simple names runs those specs, even alongside the exempt paths.

## Reusing a result

- A full local pass is reused only for the same clean tree, checkout, scope, tool versions, installed browser and environment. [The fingerprint](reuse.rs#fingerprint_for) lists them.
- A model result is kept while its [declared inputs](<../../docs/design/reviews/Local Verification.md#kept-model-results>) are unchanged. Rust and browser tests always run.
- A pull request reuses its latest earlier CI run only for the same head, base and merged tree, when every suite passed. Documentation is checked again, and a manual rerun never reuses.
- A result for the documentation-only scope never stands for a wider change.
- A push to main skips the suites only when the merged pull request verified the same tree and base.

When the base moves, even a disjoint edit to review prose can change an input read by new code.
Code changes therefore run in full again, while review prose alone still gets the documentation check.
CI still verifies the merge result after a local pass.

## Local capacity

On Linux, runs of one OS account share [CPU lanes](verify.rs#reserved) across every checkout. Elsewhere one run at a time holds the machine.
A lane has at least ten CPUs where they fit, and up to four stay free for interactive work.

The run holds a file lock that its child processes inherit and binds them all to the lane.
The lane therefore stays taken until the last child exits.
A child that explicitly closes inherited descriptors is outside this guarantee.
The non-Linux path serializes full verification with its single machine lock and its children do not inherit the lease descriptor.
A run whose tree changes while it waits stops instead of certifying another tree.

With ten or more CPUs, checks and suites overlap; an explicit `RUST_TEST_THREADS` keeps them in sequence and limits how many run at once.
[Local verification](<../../docs/design/reviews/Local Verification.md>) explains the order and shares.

Files under `ac-verify/` in the shared Git directory hold timings and reuse marks and can be deleted.

## Hosted CI

The [workflow](../../.github/workflows/verify.yml) plans the scope, then runs proofs, Rust, documentation and web side by side.
The final `verify` job accepts a skipped suite only where the plan excluded it.

- Drafts skip the suites; marking a pull request ready starts them.
- Rust runs in [three parts](rust_parts.rs#cases), each taking every third test of each binary. A failed part does not stop the others.
- Only a successful run on main writes the shared tool and download caches, and a miss still runs every check.
- Nose is unavailable there, so the local gate covers it.
- `cargo xtask non-linux-build` compiles the runner for macOS.
- A run or job list longer than one page, a missing or repeated ID, or a marker that is not unique, completed and successful also selects the full checks. A newer run is passed over only when GitHub names another pull request for it.
- A bigger runner would shorten the run further but costs hosted minutes, so that choice is the commander's.
- The [Lean cache seed](../../.github/workflows/lean-seed.yml) is a separate workflow, because landing waits for all of Verify to succeed and an optional job there could delay or fail a release.
- Should a pull request review job with a repository secret be added, it never runs pull request code, merges or approves. Before any checkout it checks that the pull request is open, not a draft, from this repository and opened by its owner; `pull_request_target` alone does not ensure this. Its secret stays in an environment limited to this repository, and its token has the least permission it needs.

The run summary shows each phase's time; overlapping rows must not be added together.

## Isolation

On Linux the [launcher](../isolated.rs#supervise) enforces isolation with namespaces and [stops a command](<../../docs/design/reviews/Stopped Test Sandbox.md>) after 20 minutes.
Its trace also names a forbidden path, port or client, but can miss an indirect one.

On other systems the [portable mode](../isolated/portable.rs) only redirects paths and settings into a private folder and fails when the checkout changes.
It is not a sandbox, so its [scope line](../verification_scope.txt) leaves the isolation proof to Linux CI.
Compilation, proof and model tools, repository checks such as `ac docs check` and `ac company describe`, package tools and advisory downloads remain trusted host operations with their normal caches.
