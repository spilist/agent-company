# Decisions outbound contract

`ac_cli::decisions` is the only outbound Decisions HTTP adapter. Every `evaluate` and
`predicate` request crosses `guard_body` after encoding and immediately before the POST.
Callers must not construct another Decisions HTTP client.

The guard reads the API credential and a complete inventory of every nonempty value in every
local vault scope under one shared vault lock. It refuses the request when any value occurs in
a JSON string, another part of the decoded body, or the exact encoded body. It does not replace
the value with a marker or truncate the request: changing judge inputs can change the answer.
Refusal returns a value-free `Withheld` error before any connection is opened. The credential
still appears only in the authorization header, never in the JSON body or an error.

Vault writes add a private scope marker beside each ciphertext. The inventory requires a one-to-
one match between ciphertext files and valid markers. If a legacy ciphertext lacks a marker, a
file is unreadable, or authentication fails, the inventory is incomplete and the guard refuses.
Re-importing or rotating that vault scope creates its marker. This fail-closed migration avoids
sending text while an unknown vault value cannot be checked.

The commander permits the main turn and board text to be sent only behind this boundary. When
`withheld` is true, a caller that has a local rule uses that rule instead of escalating the
guard error. The reviewed commander-action Stop check uses its existing structural decision;
an uncovered action still blocks for a board question. Smells and promises must use this same
adapter when they add Decisions calls and must not recreate or weaken the boundary.
