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

No reviewer has examined the rewritten note.
