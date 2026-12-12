A commander could post on the page while main was between turns and see no response until typing in the terminal.
The evidence identifies an input refusal on the reminder path and a gap in the delivery record.
The exact prompt that caused the refusal remains unknown.

## Evidence and falsifiers

The source is the two terminal statements transcribed in task ws-work-wake-main-20261212, revision 3.
The mission and the verified creation thread concern other subjects.
Times below are UTC on 2026-12-11.

- The four commander comments in the authenticated workspace view have times 22:43:54, 22:44:15, 22:45:22 and 22:50:14.
  Matching by message ID across all attempts found three in a hook claim at 22:54:04 and one in another at 22:54:40.
  Both have a null seen time.
  Main's transcript records an end of turn at 19:00:32 and the next user entry at 22:53:55.
  These records establish acceptance and later handoff only.
- A stopped poller or continuously busy main would preclude the idle reminder.
  Filtering the workspace service journal from 22:43:54 through 22:54:04 found 198 occurrences of “Agent Company reminder refused: overlord: agent input is not clear”, spanning 22:43:56 through 22:53:54.
  This disconfirms both explanations.
  The prior release recorded by the next upgrade was f22d89cb25e4, with the same delivery store and reminder code as the investigation base 912ad9310016.
  The running daemon resolved to the installed Overlord binary, with a matching SHA-256, and had started before this interval.
- The shell hypothesis predicts a refusal for a clear prompt with a background command.
  In the worker checkout a private tmux server ran Claude Code 2.1.341 with an empty temporary HOME, PATH limited to /usr/bin and /bin, and a loopback model endpoint.
  Backgrounding a sleep produced status shell.
  The vendored input check compiled with rustc against the captured ANSI frame and cursor returned true, false after typing a draft, and true again after clearing it.
  A background shell alone did not reproduce the refusal.
  The historic prompt, any suggestion and any real draft are unproven.

## Causal chain and detection

At the investigation base, delivery/nudge.rs:12–31 selects main and requires readiness.
Overlord daemon/input.rs:97–101 checks idle before the screen, and file_state/input_box.rs:83–89 requires the right marker, gap, cursor and empty or dim remainder.
A refusal consumes no input.
The controller also uses that guard for messages, but delivery/store.rs:533–537 and store/undo.rs:35 roll back a refused attempt and its acknowledgements to permit retry.
The session observation at store.rs:298–319 is replaced on change, so a later busy state erases the distinction.
The reminder journal alone cannot prove the result of a particular message send.

| Surface | Gap | Prevention |
|---|---|---|
| Attempt history | Missing scope after rollback | Log a changed refusal with message identities and a subsequent redacted prompt sample. |
| Receiver status | web/src/input-status.ts:8–11 used the owner even when main was another recipient | Project selected commander IDs and show each receiver's own evidence beside the text. |
| Poll latency | delivery/store.rs:421–436 waited for each worker before polling again | Exercise a pending worker request while main receives a decision on its own clock. |
| Reminder | delivery/nudge.rs:69–80 could take the shared fence on the same pass after refusal | Require no unread commander input in the reservation transaction. |

The invariant is that a refused message remains eligible, and a claim, a guarded send and an observed request remain distinct.
The [delivery contract](<../../../crates/ac-cli/src/workspace/delivery/Delivery Contract.md>) owns the rules and non-claims.
A later screen sample cannot establish the exact guard frame.
If the symptom recurs, match the message ID and digest in the service journal against the workspace attempt and check whether the prompt, cursor or trailing content explains the repeated refusal.
A mismatch on a verified empty frame warrants an Overlord adapter investigation by main.

## Checks and related boundaries

The isolated process tests use a stand-in Overlord and the real controller.
The busy, refusal and recovery case in command_test/nudge.rs reached a matching latest request in 10.6 seconds for a comment and a decision answer.
The stalled worker case in command_test/delivery_noise.rs reached that observation in 6.3 seconds.
The fresh timing review found another failure order.
Dropping the listener after its idle reading and before the guarded POST reproduced a retained acknowledgement with an empty pending list and a connection refused error.
The reconnect test in command_test/delivery_noise.rs now sees the pending input and exactly one guarded send after the listener returns.
A timeout or lost response remains uncertain.
The phone test in web/tests/input-status.spec.ts exercises owner acknowledgement while main waits, a lost host, a refusal and recovery.
These are fixture observations, with no claim about installed delivery, arbitrary queue depth or how long a human draft remains open.

- Same layer, ordinary inputs and answers share the fix.
- One layer up, hook handoff remains a separate intentional boundary with no seen claim.
- At the adapter, the screen check remains authoritative and the later sample is diagnostic only.
- Reminders share the fence and now yield to unread input.
  Worker exit also respects a draft and stays an intentional boundary.

Two fresh design critiques blocked on recipient continuity and serialized polling.
The revision keeps guarded sends, separates the main poll and tests both boundaries.
The implementation review passed phone presentation and blocked on reconnect and diagnostic coverage.
The repair tests an ANSI frame with an unsent draft and shares the vendored row reader to distinguish dim placeholders from plain content.
The two server clocks partition scheduling by current main membership, while the same transactional claim decides eligibility on either clock.
The page joins the current main to its projected pending IDs, matching attempts or current acknowledgements and applies the existing status rule separately for each recipient.

## Isolated terminal check

With a private tmux socket, temporary HOME, loopback model endpoint, separate daemon, separate workspace store and a background shell, the installed Overlord binary reported a single exact idle session.
The first probe had left the sleep in the foreground and observed busy throughout.
On the second run, an unsent draft caused the historical refusal and remained intact.
After clearing that fixture draft the page comment and decision answer appeared together in a user record of the actual terminal transcript in 2.52 seconds.
The workspace observed the request in 4.52 seconds.
A second background run after sharing the row parser recorded a plain draft at cursor column 24, then saw the same sequence in 2.76 and 4.78 seconds.
The loopback endpoint served no model, so this proves entry into the session only.

The [review of commander remarks](<../../wiki/Commander Remarks.md>) connects the incident to later delivery observations on the installed service (T998 and P28–30).
