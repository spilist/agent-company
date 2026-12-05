ADR metadata rules are defined in [Rules.lean](spec/Rules.lean), interpreted by [Contract.lean](spec/Contract.lean), and compiled into Rust predicates by [Emit.lean](spec/Emit.lean).
The same definitions render predicates, repair guidance, and the readable contract through `make rules`; [development](../../../../docs/Development.md) owns the commands.

## Proof boundary

Lean proves that failures match violated rules, acceptance requires all rules, adding rules cannot weaken acceptance, and accepted decisions have sources.
These properties apply to decoded values and the declared rules, not to the truth or completeness of a decision.
Proofs use Lean's standard axioms; compilation rejects warnings, including admitted proofs.

The Rust emitter, predicate helpers, YAML parser, compiler, and filesystem remain outside the proof.
Differential tests compare generated execution with the Lean reference; boundary tests cover real Markdown, YAML, file selection, and CLI exit status.
The rules require metadata for ADR inputs only; awiki owns ordinary document identity and graph checks.

## Representation

YAML frontmatter is decoded into JSON values for validation.
Blank text means spaces, tabs, carriage returns, and newlines in both implementations.
The parser rejects duplicate keys; includes and property interpolation are disabled.
Generated Rust stays committed as a build input, while readable rules and JSON IR are rendered on demand.
The generated function's formatting annotation preserves exact regeneration.

## Limits

The checker validates metadata shape, not calendar correctness, source truth, alternative quality, or runtime adoption authority.
Source-link existence and document structure are checked by awiki under the [documentation rules](../../../../docs/Documentation.md).
