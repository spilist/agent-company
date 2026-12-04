# Document contract

This domain validates repository document frontmatter through the Rust `ac docs check` command.
The executable rule definitions live in [Rules.lean](spec/Rules.lean), using the small typed IL and semantics in [Contract.lean](spec/Contract.lean).
[Emit.lean](spec/Emit.lean) derives the Rust predicates, JSON rule representation, diagnostic wording, and [format reference](../../../../docs/document-format.md).
Edit the Lean source and run `make generate` from the repository root.
`make verify` rebuilds the formal source and checks generated freshness before running Rust checks and the real document command.

## Proof and execution boundary

The Lean kernel checks these properties:

- A rule appears among failures exactly when it belongs to the ruleset and its predicate fails.
- Acceptance is equivalent to every rule holding.
- Adding requirements cannot turn a rejected document into an accepted document.
- An accepted decision passing this ruleset has a nonempty list of nonempty source strings.

These theorems concern the defined semantics over a decoded JSON value.
They do not prove that the rules capture every intended requirement or that a source is true.
The formatter that emits Rust text, Rust predicate helpers, compiler, YAML parser, filesystem, and collection-level identity check remain outside the proof.
The current executable assurance is differential comparison with the Lean reference plus tests at Markdown/YAML and file-selection boundaries.
There is no claim of a verified Lean-to-Rust compiler.
The current proof dependency audit contains only Lean's standard `propext`, `Classical.choice`, and `Quot.sound` axioms.
Lean compilation treats warnings, including admitted proofs, as errors.

JSON is the comparison interchange, and YAML is the human-authored frontmatter syntax.
Unsigned integer semantics are bounded to `u64`; floats and strings do not count as integer revisions.
For this first contract, blank text means only spaces, tabs, carriage returns, and newlines, matching the Lean definition.
The YAML library rejects duplicate mapping keys; includes and property interpolation are not enabled.
`#[rustfmt::skip]` applies only to the generated function so its bytes remain reproducible from the generator.

## Current scope

The checker validates metadata shape and conditional requirements and detects duplicate IDs among the selected files.
It does not resolve sources, validate calendar dates, compare historical revisions, inspect ADR prose, judge alternatives, or authorize runtime policy adoption.
Unknown metadata fields are currently permitted.
The [primitives](../../../../docs/primitives.yaml) remain authored domain meaning; this first generated contract covers document metadata only.

The corpus uses actual ADRs and missing fields, wrong types, conditional states, whitespace, and numeric boundaries.
A successful reference comparison is evidence for those inputs, not a proof over all possible Rust execution.
During bootstrap, weakening the generated accepted-source minimum from one to zero made the acceptance regression fail; the generated file was then restored.
