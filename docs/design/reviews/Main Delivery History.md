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
| Request order, role intervals and stored attempt identity | [SQLite projection](../../../crates/ac-cli/src/workspace/delivery/main_history.sql) and [Rust adapter](../../../crates/ac-cli/src/workspace/delivery/store/prior.rs) read the journal and materialize the generated decisions on each read. Only the store can observe row identity and query costs. | The handoff fixture challenges contradictory rows; the store fixture permits one read of the retained attempt during a pending scan. |
| Tool reminder and local lock | The [hook channel](<../../../crates/ac-cli/src/workspace/delivery/Delivery Contract.md#the-hook-channel>) assigns eligibility to Lean and the lock to the filesystem. | [Hook processes](../../../crates/ac-cli/src/workspace/command_test/hook.rs) race over one changed list. |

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

## Answers and moved conversations

On 2026-12-18 a successor was sent twelve deliveries carrying fourteen messages over twenty minutes, all several days old and none needing action.
Each was an answer to a question a former main had asked: thirteen on conversations that did not follow main, and one on a main route that was later broken.
A read-only copy of the store showed four shapes.

| Shape | Messages | Why it was sent again |
|---|---|---|
| The former main acknowledged the answer by hand with its digest during its tenure | 5 | The evidence query kept receipts only for conversations following main |
| The former main was typed the answer | 2 | The same filter |
| The former main was typed the text on a main route that a worker assignment and return later broke | 1 | Generation arithmetic no longer matched |
| The former main wrote the answer itself | 6 | Main's own posts were history only on a conversation following main |

At `72332145` the [process test](../../../crates/ac-cli/src/workspace/command_test/delivery_backlog.rs) reproduced it at the stand-in receiver: after a relief the successor was typed an answer its predecessor had been seen to receive, an answer the predecessor wrote, and the one answer nobody had received.
The messages had not stayed unread; the receipts existed and the answer route did not consult them.
Task state played no part, so retiring texts of finished tasks would have hidden this incident and dropped a correction no main received.

The missing invariant was that a text received by main duty is history for the next holder on every route that selects for main, not only on conversations following main.
[Recipient.lean](../../../crates/ac-cli/src/journal/spec/Delivery/Recipient.lean) now states it with `mainRoute`, `asMain` and `received`.
A returned conversation follows main again, and report and wait notices are already typed once for all mains, so the two main routes are the conversations following main and answers on conversations assigned elsewhere.
An answer on a conversation assigned to the reading session itself keeps that session's own reading.

Generation arithmetic was standing in for a fact the store did not record, whether the receiving session held main when it claimed.
On the copy, 336 of 843 attempts made to a main in tenure sat on conversations that an assignment or return had moved since.
A claim now records the request log position in its transaction, and once the attempt is seen or handed to a hook a tenure holding that position proves the receipt whatever happens to the conversation later.
An unobserved send keeps only its route proof: review found that otherwise a text typed into a dead pane would count as received once its conversation returned to main, and no main would be sent it.
Earlier attempts keep the route proofs.
The fourteen attempts that the unmoved-conversation rule counts on the copy all fall inside a tenure of their session by timestamp as well.
Timestamps were not used as the proof because a clock step would drop a commander message without a trace.

An unobserved send stays a receipt only where the page shows it beside the text.
Off a main route the successor is sent that answer again.
An answer cannot be amended, so a former main's own answer cannot change after its relief.
A former main that amends its own post on a conversation following main after its relief is still not sent to the successor; that predates this change and remains open.

On a copy of the store with a simulated relief, the installed build left thirteen texts on eleven conversations pending for the successor, and this change left none while the current main had nothing unread.
Those thirteen are the incident's messages off a main route; the fourteenth sat on a main route that was unbroken at the simulated relief and was pending for neither build.
The successor of the incident had by then received the commander's seven itself, by hook claims on conversations assigned elsewhere and unmoved, so its attempts without a position left no residue there.
That holds only while those conversations stay unmoved: a receipt made before claims carried a position lapses when its conversation is assigned or returned, and the text is then sent once more at the next relief.
The copy held eight commander messages the current main had received by such attempts, the seven and the one on a main route.
The process test cancels its task before the relief and the unreceived answer is still typed.
The fixture gives one answer per fact the query passes: a hand acknowledgement inside and after the tenure, a position at the bind and at the revocation, an unobserved send, a hook claim, and an earlier attempt before and after the conversation moves, then a third main and a return to main.
