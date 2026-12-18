---
status: accepted
decided_on: "2026-12-05"
sources:
  - "[Admission clarification](<../design/Initial Design Discussion.md#clarifications>)"
  - "[Structural engineering influences](<../design/Initial Design Research.md#engineering-philosophy>)"
relations:
  - kind: refines
    target: "[State ownership](<State Ownership.md>)"
    scope: formal-issue-ownership
  - kind: depends_on
    target: "[Specification origin](<Specification Origin.md>)"
    scope: contract-derivation
---

GitHub owns formal issues and PRs; ac owns assignments, execution, conversations, and knowledge.
Shared admission rules and clear domain boundaries concentrate checks at the contracts they protect.

The [engineering comparison](<../design/Initial Design Research.md#engineering-philosophy>) connects Lauren Tan's structural guidance and the public Dune method's visible ownership to these boundaries.
The operator chose design-issue admission, rather than a per-commit alternatives gate, in the [clarifications](<../design/Initial Design Discussion.md#clarifications>).

## Choice

Register and update formal issues through ac CLI and one shared GitHub adapter.
A design issue needs its proposal, at least two other alternatives, and comparison evidence before registration.
Apply the same condition when adding the label or editing the issue; review judges the alternatives' substance.
Keep core principles in working context and use templates to elicit intent, evidence, and acceptance before review.
Derive checks and repair guidance from the shared rule; failures identify the problem, the required action, and relevant documentation.
Implementation commits refer to the existing decision while its assumptions remain valid.

Colocate behavior, specifications, and direct verification by domain.
Select checks through ownership and declared dependencies, including generated outputs; unknown impact broadens verification.
Repair ambiguous structure before accumulating selector exceptions.

Use authored source size as a design signal, not a uniform failure threshold; LLM-written code is still authored source.
Judge generated output by reproducibility and build/runtime cost.

Owned code uses names, structure, contracts, and necessary machine annotations instead of explanatory comments.
A machine annotation is text that a compiler, formatter, linter, generator or test runner reads and acts on.
Rust attributes such as `#[allow(...)]`, `#[rustfmt::skip]` and `#[cfg(test)]` are annotations and are not comments; an attribute that carries `doc = "..."` or `reason = "..."` is a documentation comment in another spelling.
In TypeScript and Svelte files under web/src, a comment is an annotation only on the line its tool reads where it begins with one of these tool directives: `@ts-expect-error`, `@ts-ignore`, `@ts-nocheck`, `@ts-check`, `oxlint-disable`, `oxlint-enable`, `eslint-disable`, `eslint-enable`, `svelte-ignore`, `@vite-ignore` or `<reference`.
The directive is read only in the comment form its tool reads: `@ts-expect-error` and `@ts-ignore` when a line comment or a block comment's last line is exactly the directive after any comment markers, `@ts-check` and `@ts-nocheck` (matched ignoring ASCII case) in a leading line comment, the oxlint and ESLint directives in a line or block comment, `@vite-ignore` alone in a block comment, `svelte-ignore` in a Svelte HTML comment or a line or block comment that Svelte attaches as a leading comment to a script node, and `<reference` (matched ignoring ASCII case) in a leading triple-slash comment; a CSS comment is never an annotation.
The oxlint and ESLint disable directives also have the `-line` and `-next-line` forms.
The oxlint and ESLint directives may be followed by comma-separated rule names, with no `--` inside a rule name and no description; the Svelte directive by letters, digits, `_`, `$` and `-` in rule names, a comma immediately after every rule except the optional trailing comma, and optional whitespace after each comma. The gate follows Svelte runes mode and refuses the legacy whitespace-only spelling. The TypeScript directives have no colon or prose. A reference has one of `path`, `types` or `lib` with a nonempty quoted value, may add `preserve="true"`, and `types` may add `resolution-mode` set to `import` or `require`; or it has only `no-default-lib="true"`. Spaces in this grammar are ASCII whitespace. Any other text in the directive comment makes it explanatory.
Rule names are not checked to exist, so a line naming a rule its tool does not read is still unread by the gate and review rejects unused directives.
A mark no tool reads, such as `@recovery`, is an explanatory comment.
A file is generated, and not owned code, when it is called `generated.rs` or is in its generator's output list.
Every other comment is explanatory, and so is each line of a directive's comment beyond the lines its directive grammar occupies.
Rust documentation comments (`///`, `//!`, `/** */`) are counted in `rust-doc`, separate from `rust`, so a comment cannot survive by gaining a slash: no crate here is published and no generator reads them; TypeScript and Svelte comments share the single `web` kind.
Intent stays beside the code in the contract of its folder or the document that owns the behaviour, which names the declaration it explains with a link such as `[refresh](store/prior.rs#refresh)`; for Rust and TypeScript awiki resolves the fragment to a declaration and fails verification when that declaration is gone.
The [document contract](<../../crates/ac-cli/src/docs/Document Contract.md>) owns how verification finds comments and refuses new ones; a removed comment's knowledge moves to a name, a contract sentence or a test, and the commit that removes it says where.
Preserve legal notices and upstream attribution, and reuse proven tools, SDKs, libraries, and operating-system facilities.

## Alternatives

| Alternative | Reason not selected |
|---|---|
| Length limits or alternatives in every commit | Encourages arbitrary splitting or repeated justification rather than design review. |
| Own the entire issue and PR platform | Adds infrastructure beyond ac's distinct responsibility. |
| Skill instructions alone | Leaves the actual admission boundary unenforced. |

## Consequences

Design credentials, supported write paths, and reconciliation before claiming CLI-only enforcement over external edits.
An administrator's GitHub change must not silently become an admitted ac decision.
The [local ADR checker](<../../crates/ac-cli/src/docs/Document Contract.md>) does not enforce external issue admission.
Revisit adapter choices when observed API cost, capability gaps, or maintenance burden warrants it.
