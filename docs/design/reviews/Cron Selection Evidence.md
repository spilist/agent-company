The [cron wake](<../Cron Wake.md>) trusted a remote candidate flag even when the same row said the task had been reported.
A second path counted a waiting task's comment without an author as a message from someone else.

## Why the checks missed it

The [producer](../../../crates/ac-cli/src/workspace/worker/selection.rs#rows) offers only a row without a blocked code.
The HTTP client checked the types of the flag and task ID alone.
The wake then counted the flag before choosing a CLI.
The malformed fixtures removed envelope fields or a phase from the owned journal, leaving the candidate itself valid.

## Evidence at the wake

The [selection read](../../../crates/ac-cli/src/workspace/next_work.rs#select_call) must reject contradictory wake facts before returning a route, resuming work or starting a turn.
The server has since taken over the reading of messages and names the `unread` ones, a list the wake requires for each waiting task.
With no CLI available, the reported candidate reached CLI choice with one ready task and the missing author reached the same choice with none ready.
After validation, both [process cases](../../../crates/ac-cli/src/workspace/worker/cron_concurrent_test.rs) stop at one read with an unreadable answer and zero turns.
A secondary conversation can still belong to the reader while the task conversation is open.
A failed read after a successful route return discards the earlier candidates.

The check covers the evidence available to the client.
Only the server sees all grants and holds, and a later take still has to check current ownership.
