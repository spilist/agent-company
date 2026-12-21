A phone that switched users while a board was rebuilding showed the previous user's written message.
The [workspace contract](<../../../crates/ac-cli/src/workspace/Workspace Contract.md>) assigns drafts to their author.

## Cause and detection

The board retains its last observation across a login prompt.
The server scopes the answer by viewer and marks a held response with `AC-Stale`.
The page reset saved submissions when the viewer changed, but relied on accepting the next draft list to replace the written messages.
A stale response deliberately skips that replacement to protect edits made since the cached read.
The composer remounted for the new viewer with the shared page's old list.
The existing ownership check in a single login and the delayed submission check across logins both miss this ordering.

The phone case in [input status](../../../web/tests/input-status.spec.ts) uses two fixture identities in one conversation at 390 by 844 pixels.
It controls rejection and cache headers at the browser boundary.
Before repair one written message remained visible after the switch.
Clearing the list alone left the second user's draft missing when the next poll got a 304 with the same tag.
The page must discard the former viewer's list before deciding whether to adopt drafts and retain a validator only for draft state it can reuse.
A stale response waits for ordinary polling to avoid a tight retry loop.

## Related paths

Both manual disconnect and a rejected key lead to the same board acceptance check.
The retained first view and queued actions must also belong to the new viewer before Back or a delayed action can reuse them.
The first view already clears written messages on an identity change.
Draft writes and batch sends check the connection generation, and saved submissions use the actor's storage key.
The [composition model](../../../crates/ac-cli/src/journal/spec/Compose.lean) covers ownership in storage, while the browser test covers the visible outbox.
Two independent design reviews covered recovery and delayed operations.
This test does not measure cache rebuild latency or prove a cross-user post was accepted.
