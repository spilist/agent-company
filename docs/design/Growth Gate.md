---
profile: design
---

The files profile limits each handwritten source file to 500 physical lines and refuses growth against the merge-base record read from git, with no committed baseline file to reconcile.
Verification also prints category totals for visibility without imposing total or ratio ceilings, plus one before-to-after row per file still over 500 lines; a file that shrinks to 500 leaves the row set silently.

## Existing practice

The legacy runtime at `~/.cache/ceal-orchestration/bin/growthgate.py` classifies paths as code, tests or records and counts lexical tokens, excluding comments and layout for recognized languages, while reporting physical lines and bytes.
Its `measure` (line 178) diffs `base..new` blobs directly and `file_refusal` (line 221) refuses only when `n > limit and n > before[path]`; `byte_limit_change` (line 152) forbids removing or raising byte limits.
The threshold is configurable through `size_gate_tokens`; the retro and review paths also report totals.
The current recorded code, tests and fixtures totals are not enforced by that gate, and the notes and focus byte ceilings have separate callers.
Previously, code, tests and fixtures totals and code and test files had enforced ceilings; over-limit items could shrink, and a ceiling raise needed a challenged and approved decision.
The ceilings were lowered to measured totals and sometimes raised after approval; a November 28 revision used one percent headroom.
Commit `6c9b34f65d` retired those size refusals in favor of design review and retro measurement, and `c2162c1a65` restored the current file and alternative checks.
Ceal freezes existing crossings in `.rev-dep.baseline.json` (`docs/implementation-quality-gates.md` line 397) where `deps:update-baseline` can only remove and Issue #2448 owns reducing.
This gate adopts the legacy base-relative refusal: a merge-base record replaces the committed `length-baseline.txt` because exact records forced every one-line edit to touch one shared list, and that list churned 34 times in three days.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| Git-base refusal, no list (adopted) | Ordinary edits pass without touching a list; any growth past base fails, so the limit only tightens. Needs git and base resolution in the checker. | Legacy `file_refusal` shape; `length.rs` reads the base blob only for over-500 files. |
| Extend the document files profile | Shares the generated contract and verification entry point. | The profile already checks file constraints. |
| Single-file ceiling (`==` to `<=`) | Smallest diff. Allows growth inside a stale ceiling, so it does not only tighten. | The old exact-match rule itself required a record edit on every shrink. |
| Report totals alone | Adds visibility without bounding individual files. | Category totals can hide growth in a single file. |

## Smaller alternative

Considered: change `lines == n` to `lines <= n` in the single committed baseline (the smallest working shape).
Dropped because a file could regrow inside its stale ceiling (for example 600 to 700 beneath a 975 ceiling) without failing, so the limit would not only tighten and the blocking edit would still share one line with other branches.
Considered: print category totals alone.
Dropped because totals do not limit individual files.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| A source file is at most 500 lines or at most its merge-base record | Lean | | |
| Select files, count physical lines, read base blobs, print rows and totals | Handwritten | The filesystem, git objects and bytes are outside the model. | A process test grows a file past base and fails, then shrinks it and passes. |
| Base is merge-base of HEAD and origin/main, else HEAD; working tree is the subject | Handwritten | Git history reading is a filesystem selection, not a concurrency interval, so no TLA+ model owns it. | A test with a real git repo covers growth, shrink, rename, a new file and no-git fallback. |

## Recommendation

The [document contract](<../../crates/ac-cli/src/docs/Document Contract.md>) emits the admission rule for the files profile.
The checker compares the working tree against the merge-base of HEAD and origin/main (otherwise HEAD, with a printed `HEAD fallback` warning; with no git base it fails closed to 500 with a printed `size facts unavailable` line), counts a missing base blob as 0, follows one rename via `git diff --name-status --find-renames`, and rejects an unknown `--base` revision.
`vendor/` files are counted in totals but not length-enforced because that tree is a git-subtree import from corca-ai/overlord at `d8f061b7c9eaa2a7b6661e9861706ee28953f0e4` (`vendor/overlord/AC-INTEGRATION.md`).
Rust and rust-test totals classify whole files by whether their path contains `test`; generated files are reported separately.
The checker also uses the [journal generator’s output paths](../../crates/ac-cli/src/journal/spec/Main.lean) for Rust and TypeScript files with other names. A similar filename alone grants no new exemption. Generated freshness checks the files against their Lean definitions.
Lean and TLA+ totals exclude generated files, docs counts repository Markdown, and web counts TypeScript and Svelte under `web/src`.
The docs CI job checks out with `fetch-depth: 0` so the merge-base exists there; this is a CI change and lands as a pull request held for a green run.
Shrinking needs no bookkeeping: a shorter file passes and its before-to-after row shows the shrink.

## Shrinking the current over-500 files

Fourteen files are over 500 lines on the merge-base. The owner of each file splits it along its existing concern the next time that file is meaningfully changed; no central list edit is needed and each shrink shows in the before-to-after output.

| File | Lines | Shrink direction |
|---|---|---|
| `crates/ac-cli/src/workspace/command_test.rs` | 975 | Move cases into the existing `command_test/` modules by concern. |
| `crates/ac-cli/src/workspace/command_test/builtin_github_test.rs` | 766 | Split builtin GitHub cases from delivery cases. |
| `crates/ac-cli/src/conversations/context_hook/tests.rs` | 655 | Split hook input and recovery cases by owner. |
| `crates/ac-cli/src/workspace/landing/github_provider.rs` | 624 | Split provider reads from write helpers. |
| `crates/ac-cli/src/workspace/command_test/delivery.rs` | 599 | Split by delivery operation. |
| `crates/ac-cli/src/journal/spec/Board.lean` | 598 | Split board rules by vocabulary. |
| `crates/ac-cli/src/workspace/delivery/store.rs` | 585 | Split store rows by operation. |
| `crates/ac-cli/src/conversations/sources.rs` | 570 | Split source readers by kind. |
| `crates/ac-cli/src/conversations/spec/Containers.lean` | 528 | Split container rules by vocabulary. |
| `crates/ac-cli/src/workspace/command_test/delegation.rs` | 526 | Split delegation cases by decision. |
| `crates/ac-cli/src/conversations/tests.rs` | 526 | Split conversation cases by feature. |
| `crates/ac-cli/src/conversations/context_hook.rs` | 520 | Split hook stages by owner. |
| `crates/ac-cli/src/conversations/command_test/sources.rs` | 515 | Split source cases by kind. |
| `crates/ac-cli/src/workspace/worker/mod.rs` | 503 | Split worker stages by owner. |

## Acceptance

A file growing past its base record fails, a new file over 500 lines fails, and an ordinary one-line edit at the same length passes with no list to update.
The generated Rust matches the Lean definition and verification prints the seven category totals plus the before-to-after rows.
Each of the fourteen files above shrinks in a later change owned by its area; this design records who and how without scheduling a separate shrink issue.
