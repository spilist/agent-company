Review of the first [relief design](<../Relief.md>) and its implementation on the unpushed branch `work/relieve`, at the shipment boundary, for size.

## Size review

The delegating session reviewed head `b7a573e`, which added 1,331 lines for one atomic `relieve` operation with a Lean model, a TLA+ model, a command and a process test.
Its findings reached the author as one list, and the wording below is that list's.

- One holder is already enforced by the unique index on unrevoked commissions. Act Before Ship: the new invariant and its model are dropped.
- A stale relief is already refused, because `revoke_commission` names a commission and fails when it is already revoked; the note's claim that two sessions would revoke each other unrefused was wrong. Act Before Ship: the claim is removed and the refusal is the design's evidence.
- The only thing an atomic operation adds is the absence of a vacancy of well under a second between revocation and bind, which resending the remaining requests repairs. Act Before Ship: the vacancy is stated as a limit with the condition that reopens the operation.
- The receiver check, its service-manager hook and the brief target connector units that overlord adoption deletes, and the brief is `ac workspace show` plus a paragraph. Act Before Ship: removed; the skill names what to read from `show`.

Disposition: relief is a skill over the four existing requests, with no new operation, Lean, TLA+ or Rust.

## Dry run

On a throwaway store with two registered sessions, the skill's four requests were sent as written, the first two with the key file and the last two with the incoming session's credential.
The store went from one main commission held by the first session to that commission revoked and a new one held by the second with the same scope and capabilities, the one main-following conversation rerouted with a 600-second hold, and no comment added.
The post was vacant for 224 milliseconds, between the revocation and the bind.
A second revocation of the old commission was rejected with `Commission is absent or already revoked`, a second commission was rejected by the unique index, and a repeated bind replayed its receipt.
The source in that run was a commander's workspace comment; a statement imported from a Claude Code log has not been cited in a commission yet.
The revised note and the skill have not been reviewed again.
