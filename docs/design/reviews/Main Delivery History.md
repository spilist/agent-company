A main handoff made old conversations look like fresh input and reopened answered requests.
The [delivery contract](<../../../crates/ac-cli/src/workspace/delivery/Delivery Contract.md#main-handoff>) owns selection across relief.

## Diagnosis

At `4a7ae463`, binding a successor could create pending input even when the prior holder had already acknowledged the latest text.
A session identity alone cannot distinguish a worker receipt from one given while holding main.
The successor could also owe a reply that the prior main had already provided.

1. Binding rerouted every role conversation in `workspace/lifecycle.rs:131`.
2. `workspace/delivery/store.rs:18` tested only the new session's acknowledgement and excluded only that session's own messages.
   The previous holder's responses became inbound messages.
3. `workspace/owed.rs:27–28` required the current holder's identity even for historical responses and resolutions.
   The reply reminder and hook consumed that projection independently of delivery.
4. The missing invariant was that changing holder preserves main's exact delivery and response history, while an unresolved reply or a new text still reaches the successor.

A disposable workspace with a hand acknowledgement and a second binding reproduced the replay without a pane, network delay or new input.
A separate reasoned resolution reopened on the same transition.
Both assertions failed before repair, ruling out transport delay as a necessary cause.
This diagnosis does not attribute the timing of any particular live pane delivery.

## Detection and siblings

| Surface at the original revision | Missed state | Smallest check |
|---|---|---|
| `workspace/command_test/delivery_history.rs:16` | The handoff crossed an unanswered question only | Bind after an exact receipt and inspect pending IDs |
| `workspace/command_test/delivery_relief.rs:52` | A notice survives a vacancy but no previously delivered commander message competes | Check the exact text typed after the bind |
| `workspace/command_test/brief.rs:62` | A decline was tested, a resolution was not | Compare standing after resolving, declining and editing |
| `web/tests/input-status.spec.ts:7` | Explicit reassignment only | Exercise real role replacement with an outstanding reply |

These were gaps in the inputs exercised by tests.
At the same layer the pending projection and transactional claim now share one filter.
Above it the page reports the previous main receipt and outstanding reply separately.
Below it the hook and idle reminder reuse the existing selection and debt projections.
Worker assignment, report notices and answers to main on delegated conversations retain their distinct routes.

The other failure was treating reply resolution as instruction cancellation.
The command documented at `0cddfd89` and in the [operations guide](../../../web/Workspace.md#reply-from-a-delegated-cli) records why an observed text needs no reply.
The later brief at `458791a8` grouped resolutions with declines in `workspace/brief.rs:117`.
A response can close the obligation to reply while the instruction remains valid.
Only an explicit decline on the current text invalidates it, and later messages without a link can still leave earlier instructions uncertain.

## Rule placement

| Decision or boundary | Owner | Evidence |
|---|---|---|
| Which retained attempts and hand acknowledgements count after a change of holder | [Recipient.lean](../../../crates/ac-cli/src/journal/spec/Delivery/Recipient.lean) defines `sameRoute` and `priorEvidence`. | [HTTP trials](../../../crates/ac-cli/src/workspace/command_test/delivery_relief.rs) exercise observation, refusal and transport uncertainty. |
| Which messages reach a successor and whose reply settles the conversation | The same specification defines `incoming` and `responder`. | [Handoff fixtures](../../../crates/ac-cli/src/workspace/command_test/handoff.rs) cross role changes, worker assignments and returns. |
| Which outcome invalidates the current instruction | [Delivery.lean](../../../crates/ac-cli/src/journal/spec/Delivery.lean) defines `invalidates`. | The handoff fixtures compare a resolution, a decline and an amendment. |
| Request order, role intervals and stored attempt identity | [SQLite projection](../../../crates/ac-cli/src/workspace/delivery/main_history.sql) and [Rust adapter](../../../crates/ac-cli/src/workspace/delivery/store/prior.rs) read the journal and materialize the generated decisions per connection. Only the store can observe row identity and query costs. | The handoff fixture challenges contradictory rows; the store fixture permits one read of the retained attempt during a pending scan. |
| Tool reminder and local lock | [Busy receiver design](<../Reaching A Busy Receiver.md#rule-placement>) assigns eligibility to Lean and the lock to the filesystem. | [Hook processes](../../../crates/ac-cli/src/workspace/command_test/hook.rs) race over one changed list. |

The existing claim and undo transaction still owns concurrent sends.
The temporary table is derived from the current read and adds no persistent transition.

## Verification

The [handoff tests](../../../crates/ac-cli/src/workspace/command_test/handoff.rs) distinguish exact receipts, a former holder acting as a worker, new text, outstanding replies and reasoned resolutions.
The [controller test](../../../crates/ac-cli/src/workspace/command_test/delivery_relief.rs) records an attempt, rotates through vacancy and checks the stand-in receiver's second text.
The [browser test](../../../web/tests/input-status.spec.ts) checks the original receipt, visible reply obligation, later reply and renewed waiting after an edit.
The SQL plan test checks indexed reads of request history and collected delivery evidence inside the selection.
The [store test](../../../crates/ac-cli/src/workspace/delivery/store/tests.rs) follows the same handoff through a main route with two messages in one retained attempt and a third message still due.
These fixtures establish producer and consumer behavior in isolation.
They do not establish live pane identity, hook trust, model comprehension or the semantic adequacy of a response.
Independent critique is warranted before landing because missing a real input would be worse than a duplicate.

## Retained attempts after review

At `17129801`, a simulated HTTP 500 with no pane observation followed by relief sent the same text to the new holder together with a vacancy comment.
The stand-in receiver saw both messages.
The transport preserved the attempt and recorded its problem at `delivery/store.rs:441–445`.
The selection at `delivery/store/selection.rs:32–41` discarded that evidence unless the pane had observed the attempt.
The page at `web/src/input-status.ts:24–27` also treated an unobserved HTTP 200 as a previous main receipt.
A handoff had been tested for a successful send without checking the page's evidence class.
The new fixture compares the successor's actual text after 200, 409 and 500 and checks the original attempt identity.
The distinguishing event is a committed undo, which removes the attempt and restores eligibility.

The previous query also looked inside every candidate delivery document for each comment on a dense route.
An index on session, thread and generation could not narrow this search when all three were shared.
The new scan collects one entry per previously held message in a connection-local temporary table and refreshes it even if the request log has not moved, since an undo writes only delivery state.
The stress fixture used 1,500 automated posts and 1,500 earlier attempts in one conversation under a real successor bind.
It also checks that contradictory attempt IDs, thread IDs, session IDs, provider IDs, generations and text digests leave input eligible.
Three isolated debug CLI reads on that workload took a median 17.92 seconds at `17129801` and 0.94 seconds with the new query.
Both runs left the single unread commander message pending.
Its three-second bound later failed under machine load at 3.101 seconds with the query unchanged.
Reintroducing the per-message search through the route index passed the plan shape check and took 14.75 seconds against that bound.
The process fixture now keeps one consistent and six contradictory attempts without a clock.

The first replacement inspected compiled cursors and required a literal `SCAN d` in the collection plan.
The plan described one statement, so it could miss repeated executions by the caller in `delivery/store/prior.rs` and reject an equivalent alias.
The store fixture instead exposes the single attempt through a temporary view that rejects a second visit during `pending`.
The successor must receive only the third message.
This checks repeated reads on the tested connection and route. It cannot detect work on a separate connection or repeated parsing of a document already in memory.

## Older journals

Earlier acknowledgement requests can lack a digest.
The original fixture always used the current request shape.
Removing just the digest from the stored request made the next snapshot fail with a null argument to the generated evidence predicate.
SQLite equality with an absent digest yields null.
The adapter now passes false for that comparison, so an older request cannot establish the current text.
The process regression requires a readable snapshot, pending input and a reply still owed by the successor.
