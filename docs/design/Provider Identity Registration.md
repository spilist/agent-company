Provider identity registration must accept existing and future CLI providers without granting an adapter or delivery authority.
This candidate is the first bounded change toward the [interactive runtime](<Interactive Runtime Migration.md>), not implementation of its full adapter or migration boundary.

## Consumer outcome

An authenticated commander can register an interactive member using a stable provider kind such as `muse`, `opencode`, `codex` or `claude`, then see that exact kind and provider session in the existing workspace and CLI.
Adding a future provider does not require changing a closed Rust or TypeScript enumeration.
Registration alone does not start, discover, attach to, authenticate with, send input to or approve any provider, and does not prove a provider exists or is safe to use.
The existing Codex-only delivery connector remains Codex-only until a separately reviewed adapter is qualified.

## Contract

The `engine` wire field remains a string to preserve old commands, records, receipts and public views.
A valid provider kind is one to sixty-four ASCII bytes: a lowercase letter optionally followed by lowercase ASCII letters, digits or single hyphens, ending in a letter or digit.
For example, `a`, `muse` and `future-cli2` are valid; `-a`, `a-`, `a--b`, `A` and `a/b` are invalid.
A syntactically valid unknown kind may register, but does not gain a connector, capability or fallback through its name.
Invalid input is rejected before any session, receipt or database change; new commander-only registration keeps existing grants and immutable request replay semantics.
Existing `codex` and `claude` values and their exact JSON representation are unchanged.
Each kind is an opaque identifier, not an executable path, CLI argument, host, adapter selection, authority grant or network destination.
It is case-sensitive and cannot contain whitespace, slashes, shell metacharacters or Unicode confusables.

Lean defines the canonical character classes, transition table and length bound, from which executable Rust is generated.
Proof establishes the length bound and rejection of any invalid character, plus representative empty, separator and accepted cases; broader correspondence is tested against an independent Lean evaluator.
The Rust deserializer or common registration boundary applies it consistently to new requests while existing persisted JSON and receipts remain readable.
The TypeScript session projection treats the field as a string and renders it as text, not HTML.
The existing Company and connection panel shows registered sessions with their label, provider kind and provider session identity, including newly registered sessions without a connector observation.
An absent connector observation does not assert current unavailability or failed enrollment.
The existing delivery store's identity and Codex guards stay intact; unknown or unsupported providers never reach the native Codex adapter.
This slice does not replace durable session IDs, introduce execution modes, or define provider discovery and transport capabilities.

## Storage and rollback

A transaction upgrades journal schema 6 to 7 before any new-kind registration can be accepted.
The migration preserves existing database rows and immutable receipts; no old row is re-encoded merely to change the schema number.
The previous schema-6 controller startup, workspace and journal snapshots, and transactional writers reject schema 7; verify these routes with the exact previous installed binary against an isolated migrated store containing a `muse` session.
The previous standalone `workspace key` can still open a schema-7 store and read an existing session without a schema check.
Do not run old standalone tools on the upgraded store; schema version alone does not fence all old readers or key creation.
Before any controlled installation, stop writers and retain a consistent full-store backup and matching prior release.
Rollback to that release is safe with the backup only after explicitly preserving and reconciling every later write; never silently overwrite later work with the pre-migration backup.
If later work cannot be reconciled, leave rollback blocked and use the current release or a separately reviewed forward repair.
Schema gating is not itself a reversible data migration and does not establish reconciliation.

## Evidence and review

A real HTTP or CLI boundary test registers `muse`, `opencode` and one unknown future provider, reads exact values back after restart, and verifies old Codex and Claude rows remain byte-equivalent.
Representative malformed kinds, unauthorized registration and altered request replay must be rejected without partial effects.
An identical replay returns the original receipt without adding another row.
Desktop and mobile browser checks find the exact registered session in the Company and connection panel before any delivery, without implying a connector observation.
A registered non-Codex provider must fail the existing delivery poll without a claim or provider effect.
Compare actual Rust validation with independent Lean evaluation on representative valid and invalid identifiers and boundaries; test the generated browser projection using existing workspace scenarios.
Qualify migration and restore with a copied schema-6 store and the actual old binary; retain before/after row comparisons and prove an attempted downgrade cannot serve the new database.
The independent implementation reviews must examine existing stored-row compatibility, actual downgrade boundaries, and whether a malicious identifier can cross an execution or authority boundary.
This candidate has no claimed installed result until separately integrated, deployed and observed.

The [implementation review](<reviews/Provider Identity Implementation.md>) preserves the independent verdicts, repairs and bounded follow-ups.

The [qualification record](<Provider Identity Qualification.md>) distinguishes the installed continuity observation from isolated new-provider tests.
