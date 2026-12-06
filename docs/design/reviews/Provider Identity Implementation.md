Two independent contexts reviewed the provider registration implementation before installation.
Fresh-Eye Satisfaction: parent-delegated.

The intent context `/root/provider_impl_intent` and state context `/root/provider_impl_state` blocked `aef8c646a15cc53218a45eb389740367af649d45`.
The intent review found separately hard-coded Lean and Rust rules, a valid long name clipped in the mobile panel, and insufficient immutable-row evidence.
The state review independently found the same rule-origin defect, generated freshness failure and insufficient general proof.
Both reviews were read by the parent; neither reviewed all provider internals, SSH, actual production installation or human acceptance.

The parent classified these findings **Act Before Ship**.
The initial repair `77b1a3b2864219477487631f8c44b3e3b5f180da` derives Rust tables and length from Lean, proves length and invalid-character properties, wraps panel text and asserts rendered bounds, and retains comparisons of every original session and request row.
The intent context passed these three bounded repairs, independently confirming four original session rows and 139 original request rows were unchanged, with exactly one new row in each table.
The state context found the start and accepting states were still independently hard-coded and retained its block on that repair.
The parent then derived those states and the invalid category from the same definition in `ac4e1973121db7b7701f95b84eaef73cb4cf16a3`; the state context passed that bounded follow-up.
The original blocks remain preserved.

The intent context corrected an initial mutation experiment that accidentally used a concurrently changing checkout.
Its repeated experiment used immutable `aef8c64` source and confirmed the original formal-rule mutation did not change emitted bytes; the invalid first experiment is not acceptance evidence.
The repaired emitter changes when the length, category or transition definition changes; independent Lean/Rust comparisons retain the ASCII and Unicode boundary assumptions.
The state context independently confirmed `d10d5ce` updates the existing exact Nose exception for the same three independent authority/dispatch matches, with zero shared whole source lines.
Full verification at `d10d5ce` completed successfully; `ac4e197` changes Lean source but leaves generated Rust bytes unchanged and passed regenerated freshness, formatting and affected correspondence checks.

These passes do not establish live schema migration, later-work reconciliation during rollback, remote execution, a non-Codex delivery adapter or human acceptance.
