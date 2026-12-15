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

While the board is being read, the first view's decisions are drawn without `grounds`, so the link goes through the existing queued open, which runs once the board arrives for the same identity.
The first version keyed this on `asked` alone; the shipment reviews found that a recovery read after a lost receipt or kept text never sets `asked`, and that a failed read kept `asked` true and stopped grounds opening in place.
The rule is now `upgrading`: asked for or recovering, and not failed; going back also cancels a queued open.
With it, the test passed 48 of 48 runs.
The widened-screen test in [decisions.spec.ts](../../../web/tests/decisions.spec.ts) now holds the phone's board read, taps **Open goals and conversations** and then the decision, and expects the conversation once the read is released; it failed 4 of 4 without the repair and passed 8 of 8 with it.
A second step sends from the first view, loses the receipt, holds the recovery read that follows, taps during it and expects the same; it failed 4 of 4 with the `asked` rule and passes with `upgrading`.
Text kept on the device at connect sets `asked` too and draws no first view until the board arrives, so it needs no rule of its own.
No test fails a board read to show that grounds open in place again afterwards.
The [workspace contract](<../../../crates/ac-cli/src/workspace/Workspace Contract.md>) and the [page guide](<../../../web/Workspace.md>) say so.

## Detection gap

The smallest check that would have fired is the held board read above: a timing-independent tap inside the window.
A check that waits on one element as a proxy for a read hides a race as soon as that element moves; `checkStack` still waits on the request field, which is now correct for its own purpose, the shared edges of the stack.

## Siblings

- Same layer, diagnostic only: the first view's `GoalPulses` **Conditions** toggle also lives in a component the board replaces, so a toggle made during the board read is likely dropped the same way.
  Not run.
  follow-up: main, when goal progress on the first view is next changed.
- Abstraction up, intentional boundary: the request field is drawn once outside both branches, so text typed during the swap stays.
- Not a sibling: in the full gate on fecb4fc5, `phone-layout.spec.ts:602` failed once with `route.fetch: socket hang up (ECONNRESET)` on a board read in its route.
  It failed 0 times in 24 repeated runs, and its shape matches the in-flight poll at fixture close that afdbf79f drained for one test.
  Unproven.
  follow-up: main.
