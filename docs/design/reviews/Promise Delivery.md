A deferred [promise](../../../web/Workspace.md#promises-and-outcomes) could pass its deadline in a quiet workspace without waking main.
A controller with a reachable main pane should deliver one reminder even if nobody writes again.

## Cause and detection

1. At the previous implementation, `workspace/operations.rs:487` called the overdue update only on writes.
2. `workspace/promises.rs:355` stored a timestamp without creating an input for delivery.
3. The clock in `workspace/server.rs:115` already ran independently, but `workspace/schedule/mod.rs:135` could rest until the next device event without considering promises.
4. The rebinding test inspected the stored timestamp after a write.
   It could pass while the pane received nothing.

With only CLI parsing and the new schedule test applied to the old implementation, the wait for controller notices expired after twelve seconds.
The existing clock now uses the earliest unbound deadline and checks it again inside the transaction that posts the notice and records its marker.
Bound outcomes retain their write-time check.
Other authors and other targets remain outside the main reminder path.
Immediate work uses the existing task link.

## Proof boundary

The [Lean definition](../../../crates/ac-cli/src/journal/spec/Promise.lean) supplies the generated strict deadline comparison.
The database selection, authorship, atomic post and delivery claim remain handwritten.
Independent review is warranted because a correct producer can still trigger a stale send.

The isolated schedule test leaves the pane unavailable until after the notices exist, resolves one promise and binds another, then starts delivery and restarts the controller.
Only the remaining promise reached the test pane, once.
Removing the resolution predicate from the claim query delivered the settled reminder too.
A separate delayed read reproduced a race in the source-link test, where a controller notice displaced the author's last comment.
The test now checks that author's own message.
The delivery query fixture also needs the promise table even for a handoff with no promises.

This checks controller progress under a running clock and available transport.
A stored marker alone cannot establish receipt, and settlement after claim cannot recall an external send.
