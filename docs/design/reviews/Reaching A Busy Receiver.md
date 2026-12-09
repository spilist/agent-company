Independent review of the design for [reaching a busy receiver](<../Reaching A Busy Receiver.md>) before any implementation.

## Typing into a working pane

One independent check, arranged by the delegating session, examined commit `c7bfdf9`, which typed the commander's input into a working pane under a new overlord guard, and adopted it with changes.
Fresh-Eye Satisfaction: parent-delegated.

- A person was defined as an author without a session engine, which holds for any actor without a session row (`workspace/delivery/store.rs:13`). Act Before Ship: only input whose actor is `commander` qualifies, and the note states that any holder of the commander key can use the channel until workspace authority attests the commander's speech; this is kept in the present note.
- The second screen reading could not be "input clear", a refusal there left a draft, and the consequence of a wrong reading, Enter approving a command, was softened. Act Before Ship in `17d8401`, then moot.
- The legacy precedent was weaker than it looked: its queue was a protocol call and its terminal typing a fixed pointer line. Bundle Anyway: stated.

## Change of direction

The commander read the revised plan on 2026-12-09 and judged the screen reading wrong: typing into a working pane rests on guessing a dialog from drawn characters, and a wrong guess presses Enter on an approval.
The note was rewritten around the agent's own hook as the only way into a running turn; typing into a working pane, the `expect_clear` guard, the wait of 30 seconds and the labels for a text typed into a running turn are removed, and no change to overlord is asked.

- The delegating session proposed `PostToolUse` for the tool boundary. Bundle Anyway: the author read the hook reference and chose `PostToolBatch`, which runs once per batch before the next model request instead of once per call.
- The reference states that hooks run inside subagents. Bundle Anyway: a subagent's tool boundary delivers nothing, by rule and in acceptance.
- Codex's hook page describes the same two outputs. Valid but Defer: Codex waits for idle until that is observed on the installed version.

## The hook channel

One independent reviewer, who read the hook reference directly, examined commit `07ac15e` and adopted it with changes.
Fresh-Eye Satisfaction: parent-delegated.

- A page reason drawn from every hook moment contradicted starting `ac` only when a marker exists. Act Before Ship: that rule, the permission-request moment and the replacement of overlord's state words are removed; the contract gains two moments, a subagent flag and one optional character limit.
- The output envelope stayed in core. Act Before Ship: the adapter renders it, in one shape for both moments, additional context without a `decision`.
- The limit was given in bytes and the first line as a command. Act Before Ship: 10,000 characters from the adapter, and a first line that states who posted the text, where and when.
- The note said the text never reaches the transcript. Act Before Ship: corrected; the transcript keeps it and replays it on resume, the adapter must not mark the imported row as a person's, and hook details reach the debug log.
- Time limits and failure were unstated. Act Before Ship: 5 seconds for the hook, 2 for the claim, and a failed hook lets the turn proceed without the text.
- How the hook proves its session was the least certain part. Act Before Ship: the marker holds the endpoint and the credential path, one authenticated claim is checked and recorded in one transaction, and the note says any process of the same OS user can claim.
- "Seen" claimed more than a hook can show. Act Before Ship: the page says handed at the claim, and acceptance checks the transcript for the delivery id.
- A missing marker folder would bring the silent wait back. Act Before Ship: the page says the channel is off and why; the note says why the store's change counter does not replace the marker.
- The open question on the stop. Act Before Ship: decided, a stop with pending input continues the turn, and no question remains.
- Whether `PostToolBatch` runs inside subagents is not documented. Bundle Anyway: acceptance records it, with the event a subagent's stop arrives as.

## The implementation

Two independent reviewers, arranged by the delegating session, examined the implementation at commit `752c430`, one for correctness and one for size, and both adopted it with changes.
Fresh-Eye Satisfaction: parent-delegated.

- The note still called the hook behaviour read and unobserved. Act Before Ship: it now states what one throwaway session showed and what that run did not cover.
- Marker sync removed every file it did not want, so a second controller sharing the runtime directory could wipe live markers. Act Before Ship: it removes only markers naming its own endpoint, under test.
- A `Stop` carrying an agent id could claim. Act Before Ship: any moment a subagent raised is refused, under test.
- Two mutants survived, a reserve not applied to the batch and a hook claim that takes any due conversation. Act Before Ship: both are killed by the process test.
- Two limits were unstated. Act Before Ship: the note names the skipped rows typed later out of order and the words shown as handed that never arrived.
- Size. Act Before Ship: two helpers are inlined, the theorem restating two definitions and the Lean first line are removed, a test that slept eight seconds, one assertion and one helper are dropped, and two contract sentences that repeated the note are cut.
