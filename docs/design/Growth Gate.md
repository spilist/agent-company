---
profile: design
---

The files profile limits each handwritten source file to 500 physical lines, with shrink-only records for existing excess.
Verification also prints category totals for visibility without imposing total or ratio ceilings.

## Existing practice

The legacy runtime at `~/.cache/ceal-orchestration/bin/growthgate.py` classifies paths as code, tests or records and counts lexical tokens, excluding comments and layout for recognized languages, while reporting physical lines and bytes.
Its pre-commit and landing paths reject a changed code file above 6,000 tokens if it grows, and a commit-message and landing check require a smaller alternative when code grows by more than 1,000 tokens by default.
The threshold is configurable through `size_gate_tokens`; the retro and review paths also report totals.
The current recorded code, tests and fixtures totals are not enforced by that gate, and the notes and focus byte ceilings have separate callers.
Previously, code, tests and fixtures totals and code and test files had enforced ceilings; over-limit items could shrink, and a ceiling raise needed a challenged and approved decision.
The ceilings were lowered to measured totals and sometimes raised after approval; a November 28 revision used one percent headroom.
Commit `6c9b34f65d` retired those size refusals in favor of design review and retro measurement, and `c2162c1a65` restored the current file and alternative checks.
The new gate takes the shrink-only treatment of existing excess and the recorded ceiling idea, while counting lines as requested here.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| Extend the document files profile | Shares the generated contract and verification entry point. | The profile already checks file constraints. |
| Port the legacy gate | Adds token counting and another tool. | The legacy gate uses its own tokenizer. |
| Report totals alone | Adds visibility without bounding individual files. | Category totals can hide growth in a single file. |

## Smaller alternative

Considered: print category totals alone.
Dropped because totals do not limit individual files.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| A source file is at most 500 lines or exactly matches its over-500 record; stale records fail | Lean | | |
| Select files, read records and count physical lines | Handwritten | The filesystem and its bytes are outside the model. | A process test grows a file beyond its record, then shrinks it and lowers the record. |

## Recommendation

The [document contract](<../../crates/ac-cli/src/docs/Document Contract.md>) emits the admission rule for the files profile.
The baseline records existing excess and must be lowered or removed as files shrink.
Reviewers must reject unjustified additions or increases to the baseline because the check cannot compare it with an earlier revision.
Rust and rust-test totals classify whole files by whether their path contains `test`; generated files are reported separately.
Lean and TLA+ totals exclude generated files, docs counts repository Markdown, and web counts TypeScript and Svelte under `web/src`.

## Acceptance

A file growing past its record fails, and shrinking it passes after its record is lowered or removed.
The generated Rust matches the Lean definition and verification prints the seven category totals.
