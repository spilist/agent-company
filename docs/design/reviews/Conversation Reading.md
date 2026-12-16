A send could disappear before the server view caught up, and the page repeatedly scrolled away from older messages.
The commander reported both in workspace comment `38567de0-f25b-484e-976a-9f1bc2f7d7a0` after a three-image send.

## Reproduction and cause

At `912ad93`, Chromium used a disposable workspace at 1280×800 and 390×844 with touch.
The probe ran in the worker checkout with a temporary `HOME` under `.worker` and a path restricted to the Node bin directory, `/usr/bin` and `/bin`.
It held the draft PUT, command POST and state response separately.

- Send three PNGs and hold the state response after a successful POST.
  No body appeared in Conversation at any of the three boundaries.
  The composer held the draft, [the page](../../../web/src/routes/+page.svelte) removed it on receipt, and [Conversation](../../../web/src/Conversation.svelte) drew only observed records.
  Receipt and visibility had no common owner between them.
  The controller already stores the request key as the comment ID in [support.rs](../../../crates/ac-cli/src/workspace/operations/support.rs).
  The [composition rule](../../../crates/ac-cli/src/journal/spec/Compose.lean) retires the echo on that observation, even if the receipt is still in flight.
- After 15 replies, scroll to 590 pixels and change another thread.
  The pane jumped to 1258 on desktop and 2187 on phone.
  A reply in the open thread jumped to 1315 and 2267.
  Releasing the three-image state response jumped to 2353 and 3102.
  Each snapshot rebuilt the list, and the effect in Conversation at line 39 of the baseline called `scrollIntoView` whenever the rebuilt list was nonempty.
  It knew neither the current scroll owner nor what the reader was looking at.
  [ThreadPane](../../../web/src/ThreadPane.svelte) owns the scroller including reports and the composer boundary.
  The [reading helper](../../../web/src/reading.ts) measures the visible element and follows the bottom only while the reader is there.
- Attach three pictures at the bottom.
  Shrinking the pane left 73 pixels below the viewport at both widths.
  A fast editor collapse followed by a keyboard resize can also clamp the scroll offset before the resize callback.
  On desktop the offset fell from 1493 to 1367 while the eventual viewport height fell from 445 to 271.
  This is a resize while following, so the browser's clamp must not detach the reader.
- Start a new post, hold its receipt, then open another conversation and type.
  The receipt replaced that conversation on both screens.
  The page now checks the current location before opening the new post.
- Refuse a comment with HTTP 422.
  The global error moved the first message down about 37 pixels on both screens.
  The active draft now carries the error and remains editable.
  Hovering over Send also left its tooltip over the next draft, so a focused input suppresses that hover hint.

## Review findings

The first implementation left a desktop card and send control counting the outgoing message as unsent.
The shared list of editable drafts now excludes projected comments.
A 422 after scrolling up also left a false **New messages** button at both widths.
The button now counts arrivals from the recorded timeline and uses the outgoing status while a send is in progress.

Holding a draft save, reopening the conversation, typing a second text and refusing the save left only the newer text.
The previous component owned the promise and the new component had overwritten the backup.
[Composer](../../../web/src/Composer.svelte) now reconnects to the same promise by draft ID and keeps the local backup until the result arrives.
The mounted input restores refused text and images ahead of newer work.
Holding Write, queuing Send and changing identity also showed the old author's text under the new identity.
The page separates local records by actor and checks the connection before dispatching a queued write and between posts in a batch.

The first full verification caught two places where the new resize handler overrode an explicit reveal.
A [decision address](../../../web/tests/decision-rich.spec.ts) happened to reach the bottom before evidence loaded.
Following the extra 601 pixels then moved the decision from 249 pixels down the screen to 352 pixels above it.
An explicit jump now relinquishes the decision's scroll ownership.
Tapping a [virtual keyboard key](../../../web/tests/decisions.spec.ts) moved focus off the textarea, which let the extra 54 pixels of keyboard height push the answer out of view.
The keyboard itself now keeps control through the resize.

## Retrying a new post

A lost receipt and a delayed first attempt have different navigation lifetimes.
The first attempt saved permission to open a single new post with the pending command.
A manual retry then sampled the reader's new address and treated it as the original destination.
At both tested widths a retry replaced the newly opened conversation and hid its draft.
The same-thread comment retry never exercised this path because only a new post opens a conversation.

The [page](../../../web/src/routes/+page.svelte) now passes the original address only to the first attempt.
A retry reuses the request key without carrying any navigation instruction, including when reading older saved records.
The [retry check](../../../web/tests/reading.spec.ts) requires one recorded post, the same conversation address and the same visible draft after refresh.
The delayed first attempt, ordinary comment retry and successful new request have separate coverage.

## Detection and limits

The old sending check measured composer geometry and eventually found the sent body.
It never required a visible conversation entry while any request was held or measured a visible line after scrolling up.
[Browser coverage](../../../web/tests/reading.spec.ts) checks the rendered conversation, drafts, pixel position, jump action, unknown receipt replay, actor changes, delayed navigation, and two identical messages across a stale poll.
[Layout checks](../../../web/tests/comment-layout.spec.ts) exercise the keyboard resize.
Two independent reviews were requested at design and implementation because a changed request order could otherwise duplicate or lose input.
The task conversation holds the verdicts.

The sweep used a fixture server and emulated viewports.
It makes no claim about a physical keyboard, an installed update or agent delivery.
Decision links and explicit editor reveals intentionally retain scroll control.
Report replies stay on their cards.

## Opening a decision in an existing pane

At desktop width, opening a thread from Recent and then choosing Read grounds for that thread keeps the reader mounted.
The reader used to check the URL only at mount, so it still followed the bottom when the evidence arrived.
The first line moved from y=290 to y=−280.
A fresh deep link already worked, so repeating that test would miss the failure.

The [pane](../../../web/src/ThreadPane.svelte) now gives the reader the selected decision at mount and updates it on a new selection.
An explicit jump still returns to the latest message.
The [same-thread check](../../../web/tests/decision-rich.spec.ts) holds the evidence response, measures the question before and after release and verifies the draft survives.
The phone deep link and ordinary incoming message tests exercise the other two entry paths.

The stale-poll fixture uses a saved pre-send state in WebKit because that engine refuses a simulated HTTP 304.
Chromium still receives the 304.
Both checks require two distinct comments and no pending status once the page observes the recorded messages.

The reverse transition matters too.
Recent and search can open the current thread without a decision.
The address synchronizer checks the path, so it missed the change when only the decision query needed to go away.
The [plain link check](../../../web/tests/decision-rich.spec.ts) reproduced the stale decision in the address.
The page now records ordinary entry as a separate history item and the mounted reader returns to the latest message.
The check follows Back and Forward, reloads and checks the saved draft and closed grounds.

## Recovery while reading

The external review of the combined branch at `09b6e22` found that a retry could open a post over a newer conversation.
The following failures reproduced in the disposable browser fixture using the same isolation and widths as above.
The starting point was the open pull request at `35597f55`.

- Let the server commit a single new post, drop the response, open another conversation and type a new draft.
  **Retry saved submission** showed the new post and an empty input at both widths.
  Returning to the company board before retry also opened the post over that board.
  The page saved an `opens` flag at line 227 but took a fresh address at line 235 on each retry, so line 257 checked only for movement during that attempt.
  The original attempt checks the board page where Send began again on receipt.
  An open conversation supplies no board page. Manual recovery never carries the original navigation permission.
  The server still receives the same key and payload.
- Abort a comment POST in a short conversation.
  The first message moved down 37 pixels on desktop and 78 on phone, then back on retry.
  The global notice at line 431 shifted the entire frame and the observer at line 350 moved the fixed pane by the same amount.
  A reader at scroll offset zero cannot scroll back any further to compensate.
  In an open pane the recovery action now sits inside the dock above the textarea, below any written drafts.
  The first message stayed at y=214 and the textarea at y=702 on desktop through loss and replay.
  Phone positions stayed at 242 and 742.
- With recovery visible, scroll 15 pixels above the end of a longer conversation and retry.
  In the first repair, expanding the reader clamped the scroll position to the bottom.
  The scroll handler at line 25 ignored that resize only when following, so the next reply moved the line by 57 pixels on desktop and 80 on phone.
  The reader now preserves its mode through a resize.
  The browser can still clamp to the available range, but the next reply leaves the visible line in place with **New messages** available.

The delayed receipt case in the original reading test at line 134 never exercised a second attempt.
The [reload test](../../../web/tests/workspace.spec.ts) at line 88 exercised only the original board.
The reading tests now check both changed destinations, the newer draft, one server record, and the visible line after a further reply.
The [notice check](../../../web/tests/orch-style.spec.ts) at line 44 required recovery above the pane and then scrolled the message into view.
It now checks the visible message, reachable retry button and dock without corrective scrolling.
The same recovery action remains on the page when no conversation is open.
After reload, manual retry keeps the board open even on the original board.

## Delivery and recovery together

The first merge of per-message delivery (`1cb8e9af`) and recovery (`c7da8aee`) moved the first message down 56.39 pixels at both widths.
The [short conversation check](../../../web/tests/reading.spec.ts) caught the shift on a failed POST even though the [dock check](../../../web/tests/orch-style.spec.ts) passed.
The pane and textarea stayed put.
[ThreadPane](../../../web/src/ThreadPane.svelte) removed the previous message's inline receipt and inserted [InputStatus](../../../web/src/InputStatus.svelte) above the conversation while the submission was pending.
Hiding only that block in Chromium restored the original position with the retry button still visible.
The earlier tests on separate branches covered either the permanent status area or the new placement without measuring both together.

The first repair at `46eaab73` replaced the previous message's receipt with the pending state.
WebKit moved an older line by one pixel on confirmation.
Rounding the scroll adjustment failed to prevent a 33.59 pixel displacement in Chromium before the observer ran.
In a conversation started by an agent, the first successful retry replaced the empty input status above the conversation with the shorter Delivery summary.
The first message moved up 28.39 pixels on both screens.
The test had only covered a conversation started by the commander.

Each recorded message now keeps its own delivery information in place, including a report reply.
The pending state follows the conversation, so it cannot resize an earlier message.
The Delivery summary keeps its line even before delivery records arrive and stays hidden until then.
[Reading checks](../../../web/tests/reading.spec.ts) now exercise recovery for both authors.
The [input status test](../../../web/tests/input-status.spec.ts) checks the earlier receipt on the message itself.
WebKit rejects an intercepted HTTP 304, so its test holds the pre-commit snapshot and Chromium keeps the original network response.
Board cards keep their separate compact status, and the page retains its own notice when no conversation is open.
The reading check passed through loss and retry with the first message at y=164 on phone and y=136.19 on desktop.
A separate 390×844 touch check kept the keyboard open and the later draft intact.
When the keyboard leaves too little room for both messages, a reader following the end still sees the newest one.

## Receipt deadline and repeated runs

The [composition rule](../../../crates/ac-cli/src/journal/spec/Compose.lean) proves the echo table, and the [receipt model](../../../crates/ac-cli/src/journal/spec/Receipt.tla) proves that an unobserved request shows Receipt unknown at its deadline, counted from the commands fetch after the draft write.
Neither covers the timer wiring, the request key, the composer text or the layout, so the four author and width runs of the unknown receipt check stay.
Each run catches a defect the others miss, by mutation of the client in Chromium.
Only the phone run in a commander conversation catches a missing or longer deadline, since it alone waits for the real timer.
Only the agent conversations catch the status line above the conversation from before `f4f78797`.
Only the commander conversations catch a delivery line that disappears while the next message is unconfirmed, the first repair at `46eaab73` included.
Each width catches a shift of the input that only its own layout makes.
A new key or a cleared input on retry fails all four.
The four runs take 22 to 24 seconds in sequence, 17 of them the real timer.

That timer run used to check only a lower bound, so a deadline twice as long passed.
It now also requires Receipt unknown within two seconds after the deadline counted from the commands fetch; a deadline 1.2 times as long fails, and the observed lag was 37 to 78 milliseconds.
The original lower bound counted from the button, so slow preparation could hide an early deadline.
The phone run marks the click and the first commands fetch on the browser clock, reports preparation separately and checks both bounds from fetch to visible recovery.

### Before the request

With the draft save held 14 seconds, Receipt unknown once appeared 29.46 seconds after Send.
A second message still showed Sending… after 10 seconds without a request of its own.
A temporary browser fixture in an isolated checkout with a disposable home and a path limited to Node and system binaries reproduced both labels by holding the draft write and then the first command.
The conversation showed one active message with zero commands, then two with one command.
The page put both the posting draft and the whole batch in the departing list, and the outgoing projection treated every entry as active.
The image check even required the sending label during the draft write, while the identical comments check first looked after both commands had arrived.

The page now tags the posting draft and supplies the active request identity.
The composition proof distinguishes draft, queue, fetch, unknown and saved, with observation removing the echo and receipt facts taking precedence over batch membership.
The image check follows the draft through release to one command, and the identical comments check holds the first request to see both statuses and verify the ordered keys.
The reading jump shares the same label.
Board posts and report replies use separate written controls, outside the conversation echo.
A second route to a premature unknown receipt came from publishing pending state before persisting the retry record.
A simulated full browser store exposed a retry with zero requests.
The page now publishes pending only after storage succeeds.
The existing newer draft check fails that write once, observes an editable draft with an error and follows the next Send to one command matching the recorded comment.
Draft transport, batch order and the fetch deadline are unchanged.
The runs do not cover a server restart, a suspended page, an identity change during a send or a later input kept with Ctrl+Enter during a retry.
