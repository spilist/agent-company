Document profiles and ADR metadata rules are defined in [Rules.lean](spec/Rules.lean), interpreted by [Contract.lean](spec/Contract.lean), and compiled into Rust predicates by [Emit.lean](spec/Emit.lean).
The same definitions render predicates, repair guidance, and the readable contract through `make rules`; [development](../../../../docs/Development.md) owns the commands.
The [relation contract](<Relation Contract.md>) owns common typed metadata, rich links, and graph inference.

## Proof boundary

Lean proves that failures match violated rules, acceptance requires all rules, adding rules cannot weaken acceptance, and accepted decisions have sources.
It also proves that ordinary documents need no metadata, ADRs require it, and accepting an ADR implies accepting its common metadata.
These properties apply to decoded values and the declared rules, not to the truth or completeness of a decision.
Proofs use Lean's standard axioms; compilation rejects warnings, including admitted proofs.

The Rust emitter, predicate helpers, YAML parser, compiler, and filesystem remain outside the proof.
Differential tests compare generated execution with the Lean reference; boundary tests cover real Markdown, YAML, file selection, and CLI exit status.
The optional metadata profile knows no ADR fields; the ADR profile composes common mapping requirements with decision requirements.
The files profile describes selected files by name and byte size, and refuses archive names and sizes above the declared limit.
With `--lengths`, it also counts repository source lines and refuses growth against the merge-base record using the generated admission rule; vendored files under `vendor/` are counted but not length-enforced.
awiki owns ordinary Markdown structure and links.
The design profile adds no document rule: it checks common metadata and passes each note's presence, baseline membership, frontmatter and body to the [issue contract](<../issues/Issue Contract.md>), which owns design admission, note standing and the note template.
The [shared frontmatter parser](../frontmatter.rs) also serves issue drafts without importing either consumer's domain requirements.

Generated freshness is checked once by the build gate.
Proofs and differential execution cover pure rule implications, so separate example tests of those same implications are unnecessary.

## Representation

YAML frontmatter is decoded into JSON values for validation.
Absence, a decoded value, and malformed input remain distinct; present null, scalar, and list values fail the common mapping requirement.
Other tools may own additional metadata keys; this profile does not reject them merely for being unfamiliar.
Blank text means spaces, tabs, carriage returns, and newlines in both implementations.
The parser rejects duplicate keys; includes and property interpolation are disabled.
Generated Rust stays committed as a build input, while readable rules and JSON IR are rendered on demand.
The generated function's formatting annotation preserves exact regeneration.

## Limits

The checker validates metadata shape and declared relations, not calendar correctness, source truth, alternative quality, or runtime adoption authority.
Source-link existence and document structure are checked by awiki under the [documentation rules](../../../../docs/Documentation.md).
