Document profiles and ADR metadata rules are defined in [Rules.lean](spec/Rules.lean), interpreted by [Contract.lean](spec/Contract.lean), and compiled into Rust predicates by [Emit.lean](spec/Emit.lean).
The same definitions render predicates, repair guidance, and the readable contract through `cargo xtask rules`; [development](../../../../docs/Development.md) owns the commands.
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

## Public repository

[Worker publication](../../../../docs/Landing.md#worker-publication), the pre-push hook and the built-in GitHub provider for this repository use the [same check](public/mod.rs) on full commit IDs.
Git supplies every commit reachable from those IDs outside local `origin/main`, including side branches and earlier drafts.
The hook skips deletions and refuses objects other than commits.
The checkout must have complete history and an up-to-date tracking ref.
`ac docs sources` runs the check against the source inventory's event or local base and also scans tracked and nonignored worktree files.
The hook runs the checkout through Cargo and can be bypassed locally.
Verification after a push cannot undo publication.

The [scanner](public/scan.rs) reserves the top-level wiki and worker directories, the wiki directory under docs and both known manuscript filenames.
It checks paths, commit messages and text lines for common email syntax, home directories containing usernames, tailnet hostnames and machine labels.
The portable fingerprints cover this installation's machine names and aliases.
When those change, update the lowercase SHA-256 fingerprints and candidate lengths together.
An explicit `AC_SETTINGS` adds its machine and main labels locally.
An unreadable explicit settings file stops the check.
Binary content, encoded data, Git author metadata, external text and the meaning of prose require human review.

Each [exception](../../../../tools/public-exceptions.txt) identifies a path, category, SHA-256 of the full matching line and the role responsible for removal.
Main removes a row in the same commit as its finding.
Repeated identical lines require repeated rows.
The generated `inventoryAccepts` rule requires exact counts bounded by every parent and by HEAD for the worktree.
Before adoption the fixed tree at `83037150` supplies the initial counts.
An intermediate commit whose entire ancestry predates the inventory is measured directly against that baseline.
The outgoing tip must carry the inventory, and removing it after adoption fails even if a later commit restores it.
[Boundary observations](<../../../../docs/design/reviews/Public Repository.md>) describe the failure and the proof limits.
