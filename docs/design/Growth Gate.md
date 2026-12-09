---
profile: design
---

The repository needs bounded source growth so that future changes must reduce existing excess instead of accumulating it.
The requested gate must measure source categories and domain test ratios in `make verify`, with rules defined in Lean.
This is an incomplete proposal; no gate or thresholds have been implemented or accepted.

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
| Extend the existing document contract and structural check | Reuses generated Rust and makes the rules part of normal verification. | The document specification already emits `generated.rs` and `make verify` calls `structural`. |
| Port the legacy Python gate | Reuses its behavior, but introduces another tool and token counts instead of the requested lines. | The legacy implementation has its own tokenizer and landing integration. |
| Review growth manually | Adds no executable code, but does not bound future growth. | Recent handwritten Rust and test growth exceeded the commander's intended direction. |

## Smaller alternative

Considered: record only aggregate category totals.
Dropped because a total alone permits growth to accumulate in one file or one domain's tests.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| Category and domain selection, file and total ceilings, ratio and shrink-only admission | Lean | | |
| Enumerating files and counting their physical lines | Handwritten | Filesystem bytes and enumeration are outside the model. | Boundary checks must exercise files, ignored paths and read errors. |

## Recommendation

The candidate is to extend the [document contract](<../../crates/ac-cli/src/docs/Document Contract.md>) and structural check with Lean-defined selection and admission, and record existing excess as reviewable baselines.
A baseline edited in the same change can be raised unless a trusted earlier revision is consulted; reviewers must reject added or increased entries, as with the design baseline.
The classification of inline Rust tests must be settled before the recorded counts can be trusted.
A preliminary filename-based count found 14,382 Rust and 9,481 test lines, compared with the requested 14,301 and 9,562; the 81-line difference needs attribution before defining the category boundary.
An independent preliminary design review blocked the proposal because thresholds, domain ownership, ratio rounding, baseline integrity, inline tests and the proof boundary remain unspecified.
No implementation or final revision was reviewed.

## Acceptance

A deliberate growth over each applicable bound fails `make verify`, an existing excess may shrink, and a new oversized file fails.
The generated Rust matches the Lean rules, and the boundary checks demonstrate that the selected repository files and their line counts are observed.
