Provider identity registration must accept existing and future CLI providers without granting an adapter or delivery authority.
This candidate is the first bounded change toward the [interactive runtime](<Interactive Runtime Migration.md>), not implementation of its full adapter or migration boundary.

## Consumer outcome

An authenticated commander can register an interactive member using a stable provider kind such as `muse`, `opencode`, `codex` or `claude`, then see that exact kind and provider session in the existing workspace and CLI.
Adding a future provider does not require changing a closed Rust or TypeScript enumeration.
Registration alone does not start, discover, attach to, authenticate with, send input to or approve any provider, and does not prove a provider exists or is safe to use.
The existing Codex-only delivery connector remains Codex-only until a separately reviewed adapter is qualified.

## Contract

The `engine` wire field remains a string to preserve old commands, records, receipts and public views.
A valid provider kind is one to sixty-four ASCII bytes: a lowercase letter followed by lowercase ASCII letters, digits or single hyphens, ending in a letter or digit.
A syntactically valid unknown kind may register, but does not gain a connector, capability or fallback through its name.
Invalid input is rejected before any session, receipt or database change; new commander-only registration keeps existing grants and immutable request replay semantics.
Existing `codex` and `claude` values and their exact JSON representation are unchanged.
Each kind is an opaque identifier, not an executable path, CLI argument, host, adapter selection, authority grant or network destination.
It is case-sensitive and cannot contain whitespace, slashes, shell metacharacters or Unicode confusables.

Lean defines the canonical validator and executable Rust is generated from it, including the length and character rules; proof covers accepted syntax and rejected empty, separator and invalid-character cases.
The Rust deserializer or common registration boundary applies it consistently to new requests while existing persisted JSON and receipts remain readable.
The TypeScript session projection treats the field as a string and renders it as text, not HTML.
The existing delivery store's identity and Codex guards stay intact; unknown or unsupported providers never reach the native Codex adapter.
This slice does not replace durable session IDs, introduce execution modes, or define provider discovery and transport capabilities.

## Evidence and review

A real HTTP or CLI boundary test registers `muse`, `opencode` and one unknown future provider, reads exact values back after restart, and verifies old Codex and Claude rows remain byte-equivalent.
Representative malformed kinds, unauthorized registration, request replay and altered replay must be rejected without partial effects.
A registered non-Codex provider must fail the existing delivery poll without a claim or provider effect.
Compare actual Rust validation with independent Lean evaluation on representative valid and invalid identifiers and boundaries; test the generated browser projection using existing workspace scenarios.
The independent implementation reviews must examine existing stored-row compatibility and whether a malicious identifier can cross an execution or authority boundary.
This candidate has no claimed installed result until separately integrated, deployed and observed.
