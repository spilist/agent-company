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

## Recovery while reading

The external review of the combined branch at `09b6e22` found that a retry could open a post over a newer conversation.
The following failures reproduced in the disposable browser fixture using the same isolation and widths as above.
The starting point was the open pull request at `35597f55`.

- Let the server commit a single new post, drop the response, open another conversation and type a new draft.
  **Retry saved submission** showed the new post and an empty input at both widths.
  Returning to the company board before retry also opened the post over that board.
  The page saved an `opens` flag at line 227 but took a fresh address at line 235 on each retry, so line 257 checked only for movement during that attempt.
  The browser now saves the board page where Send began with the pending request and checks it again on receipt.
  An open conversation supplies no board page, and an older saved request without an origin replays without navigating.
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
Single-attempt navigation, same-board reload and deliberate jumps retain their existing behavior.
