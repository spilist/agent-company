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

## Conversation history on reconnect

A retained board also supplies the two high water marks for full messages and edits.
After a rejected key, the browser used the previous viewer's positions on the first request for the new viewer.
The server correctly returned the tail with no pending work, then the page replaced the conversation on the change of viewer.
The old draft test fit inside one page, so the tail looked complete.
Clearing access now invalidates both positions and the board validator together while keeping the route.
The same phone test adds a corrected opener and three 40 KB messages.
Before the change only the first viewer saw the middle message.
Afterwards the next login omits the comment cursor, starts edits at zero and displays the middle message once.

## Consumers of partial reads

Two checks from the integrated branch caught other cases where the screen did not request the data it showed.
In [Recent](../../../web/tests/conversation-fold.spec.ts), the final edit of a relay stayed at the prior revision.
The [comment preview](../../../crates/ac-cli/src/workspace/store/comments.rs) selected the beginning and end of closed conversations and omitted relay metadata.
The unscoped screen now includes visible relay records and reads their current identity before shortening the comment.
A phone board scoped to a goal does not request the additional relay history.
The browser check verifies the final text, ordering and reply attribution together.

The [repository navigation test](../../../web/tests/repositories.spec.ts) opened a matching publication from a goal at 390 pixels and reported a file mismatch.
The [wiki preview](../../../crates/ac-cli/src/workspace/wiki/preview.rs) renders only the selected conversation's publications.
The embedded reader had kept polling the goal without selecting the publication's conversation.
It now shows loading for omitted matching content and requests that conversation during refresh.
The test checks the rendered article and copy recovery at both phone and desktop widths.
These checks establish content recovery. The cost of a long relay history on unscoped refresh remains unmeasured.
