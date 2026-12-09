Independent review of the design for [reaching a busy receiver](<../Reaching A Busy Receiver.md>) before any implementation.

One independent check, arranged by the delegating session, examined commit `c7bfdf9` and adopted it with changes.
Fresh-Eye Satisfaction: parent-delegated.
The check found the reading of the legacy runtime accurate and the wait of 30 seconds right; the author's dispositions below are in the revised note.

- A person was defined as an author without a session engine, which is `ENGINE == ''` in `workspace/delivery/store.rs:13` and holds for any actor without a session row. Act Before Ship: only input whose actor is `commander` is typed into a working receiver, and the note states that any holder of the commander key can do so until workspace authority attests the commander's speech.
- The second screen reading could not be "input clear", because the box holds the text after the paste. Act Before Ship: it requires that the marker row holds the pasted text and that no dialog is shown, and the note says it only narrows a gap of about 150 ms.
- A refusal at the second reading leaves a draft that blocks later sends. Act Before Ship: the page shows that state and tells the reader to clear the input in the pane and post again.
- The consequence of a wrong reading was softened. Act Before Ship: the note says that Enter confirms the highlighted default of a dialog, which approves a command.
- The legacy precedent is weaker than it looked: its queue was a protocol call and its terminal typing a fixed pointer line. Bundle Anyway: stated, and the decision is kept.
- Acceptance lacked an empty prompt row whose input goes elsewhere and a replay of the dialog of 2026-12-09. Act Before Ship: both are added, and each must type nothing.
- An attempt typed into a running turn that `latest_request` never names had a label that never resolved. Act Before Ship: after 30 seconds it reads "Typed into the running turn; not confirmed", and the receiver's reply is the confirmation.
- Two questions were left open for the commander. Act Before Ship: both are decided, an agent's direct question waits for idle and the wait is 30 seconds, and none remains.

No reviewer has examined the revised note.
