A tap on a decision's **Read grounds** made while the light first view was turning into the full board was dropped without a trace.
Putting the request field on the first view exposed it, because the test that would have caught it had been waiting on the request field as a stand-in for the board.

## Problem

In the full gate on 81ec8a46, `first-screen.spec.ts:124` failed with `[data-decision-target] .body-html` not found after clicking **Read grounds** at 1280 px.
Repeated alone, the test failed in 7 of 24 runs on that build, every time at the same line.
The correct behaviour: given a decision on the first view, when it is tapped at any moment before or during the board read, then its question opens, in place before the board read starts and in its conversation once the board is there.

## Evidence

- A temporary probe logged state reads and same-document navigations around the click in 16 runs.
  In the 7 failures, the widened screen's board read had started, the click completed before the board answer arrived, and no navigation followed; the address stayed at the root.
  In the 9 passes, the click completed after the board answer and navigated to the conversation with `?decision=`.
- Main c4195c51's web bundle, built from its own `web/src` with the same test file, passed 24 of 24 against the same server binary.
- Restoring the preview measurement that 1833801d removed from the test before the click did not help: 5 of 24 failed.

## Cause

1. The first view draws `Decisions` with `grounds`, so its link opens the question in place and keeps that in the component's own `opened` list ([page](../../../web/src/routes/+page.svelte)).
2. When the board answer arrives, the first view's branch is replaced by the board's `Decisions`, which navigates instead, and the `opened` list goes with the old component.
3. A widened screen asks for the board as soon as the first view is drawn, so the window between the two is a few hundred milliseconds on every desktop load.
4. On main, the test's `checkStack` waited for `.composer .text` to be visible, and only the board drew the request field, so the click always came after the board.
   With the request field on the first view that wait returns at once.
5. Missing invariant: nothing carried what the viewer did on the first view across its replacement by the board, and no test held the board read to make the window certain.

## Repair

Two earlier versions chose, at the tap, between opening in place and queuing the conversation for the board.
The first keyed it on `asked` and still lost a tap during a recovery read after a lost receipt, which never sets `asked`.
The second, asked for or recovering and not failed, still lost a card opened in place after a failed read once the automatic retry brought the board, and a recovery notice could stay with no read running.
Each shipment review found the next path, because any choice made at the tap is undone by a board that arrives later for a reason the tap cannot see.

The repair now carries the reading instead of choosing.
The first view's decisions always open in place, and the page remembers the decisions open there, `carried`, through the `follow` callback of `Decisions`; reading one also drops an action queued earlier, so the latest choice wins.
When the board arrives with no queued action, for the same identity and on the boards view, the conversation opens at the last of them.
The next review round found the opposite wrong result: a carried open still firing after the reader moved on, through search, Write or Send, an identity change, or the earlier queued action.
So `need()` now drops the carry for every caller except the wide screen's own read on the boards view, and closing the card, Back, writing, sending, an identity change and a refused key drop it too.
The round after found the paths that never call `need()`: Home, opening the menu, Terminals, panels and a goal's conditions.
Listing clear sites one by one kept missing some, so one capture listener on the window now decides by where a click lands.
A control outside every decision drops the carry and an answer queued from a card; a notice such as Reconnect and a tap on blank space do not count; a click in an open, carried decision makes it the last; a click in another decision leaves the carry, and `follow` adds it.
The first form of the listener dropped a decision still open when a second one was opened, so it is keyed by the card under the click.
The board's arrival also never opens the conversation over an open menu on a phone, a panel, a terminal or settings.
A first view read again clears the recovery notice, since such an answer is drawn only when nothing needs recovering.

The widened-screen test in [decisions.spec.ts](../../../web/tests/decisions.spec.ts) holds the phone's board read in three cases and taps the decision during each: after **Open goals and conversations**, during the recovery read after a lost receipt, and after a failed board read before the retry lands.
Each expects the conversation once the read is released, and the lost-receipt case also expects the replayed request answered and stored once.
A fourth case reads a decision in place, searches in the menu while the board read is held, and expects the search results with the address still at the root; with `need()` keeping the carry it failed 4 of 4.
A fifth reads a decision in place after a failed read, goes Home, lets the retried board read land, waits until the board is drawn and two frames have passed, and expects the root address; only the click rule covers Home, and without the listener it failed 4 of 4.
A sixth opens two decisions, closes the second and expects the first's conversation when the held board read lands; the first form of the listener failed it 4 of 4.
With the carry removed, the first case failed 4 of 4; with it, 8 of 8 passed, and `first-screen.spec.ts:124` passed 48 of 48.
Text kept on the device at connect draws no first view until the board arrives, so it has no card to tap.
No test presses Back, writes, sends, taps Reconnect or changes identity with a decision carried, queues an action before reading, answers and then moves elsewhere, checks that widening keeps the carry, or drives the stuck recovery notice.
The [workspace contract](<../../../crates/ac-cli/src/workspace/Workspace Contract.md>) and the [page guide](<../../../web/Workspace.md>) say so.

## Detection gap

The smallest check that would have fired is the held board read above: a timing-independent tap inside the window.
A check that waits on one element as a proxy for a read hides a race as soon as that element moves; `checkStack` still waits on the request field, which is now correct for its own purpose, the shared edges of the stack.

## Siblings

- Same layer, diagnostic only: the first view's `GoalPulses` **Conditions** toggle also lives in a component the board replaces, so a toggle made before the board arrives is likely dropped the same way; the carry here covers decisions only.
  Not run.
  follow-up: main, when goal progress on the first view is next changed.
- Abstraction up, intentional boundary: the request field is drawn once outside both branches, so text typed during the swap stays.
- Not a sibling: in the full gate on fecb4fc5, `phone-layout.spec.ts:602` failed once with `route.fetch: socket hang up (ECONNRESET)` on a board read in its route.
  It failed 0 times in 24 repeated runs, and its shape matches the in-flight poll at fixture close that afdbf79f drained for one test.
  Unproven.
  follow-up: main.
