[Decision history](../../../web/Workspace.md) orders closed questions by the event that closed each one.
Recognition can occur after the quoted comment, with another question answered in between.

## Detection gap

At `563425b2`, the [server](../../../crates/ac-cli/src/workspace/conversation/recognition.rs) saved the recognition time independently and kept the original comment as the answer.
The [list](../../../web/src/DecisionHistory.svelte) read the comment time for both sorting and the summary, even when it showed the later recognition time inside the expanded row.
The original browser fixture recorded the choice immediately after the comment and checked the time only for a direct answer.
That sequence could not distinguish the two orders.

## Browser evidence

In a slot scratch directory with a temporary home and a path limited to Node and system binaries, the [browser test](../../../web/tests/one-question.spec.ts) placed a direct answer in another conversation between the comment and recognition.
Running Playwright with `one-question.spec.ts -g 'read closed'` showed the earlier direct answer in third place on both 390 and 1280 pixel screens.
Using the recognition timestamp for the row put the recognized decision third and the direct answer fourth at both widths.
The test compares the summary time to the server receipt.
This checks the displayed order independently of the role filter.

Withdrawals, replacements and direct answers already use their own closing events.
The conversation keeps the original comment time for its place in the discussion.
The filter still uses recorded roles and the link still opens the original question.
The repair merits a second review of the mixed order because the earlier fixture passed with either timestamp.

## Explicit corrections

The [question rules](../../../crates/ac-cli/src/journal/spec/Board/Questions.lean) allow an answered question to have a successor while retaining its answered state.
The first repair still used a successor time whenever the link existed.
Adding explicit successors to both answers at `5f765f30` exposed a later summary timestamp than the recognition receipt at both widths.
The list now selects the event by the recorded state, using the successor only for a superseded question.
The same test checks the direct answer time against the original answer comment.
