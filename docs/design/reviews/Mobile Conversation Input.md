The phone conversation keeps Overlord's HTML keyboard and displays a pending letter locally at the current selection.
Commander messages a7f684ed and d3a2c012 and screenshot 9fe95122 describe the subject and clarify which keyboard to keep.

## Diagnosis

The baseline was 7a7895fb in a worker slot with a disposable workspace, HOME under .worker and PATH limited to the web tools, Node and system binaries.
The probe used 390×844 mobile touch contexts in Chromium and WebKit.

- Focus failure reproduced in both engines.
  In `web/src/Composer.svelte:165–171` opening the keyboard on pointerdown moved Message from y742 to y463 before click.
  The click focused Space.
  Holding the keyboard out of layout in a control run kept y742 and focused Message even with the input mode change.
  The keyboard must enter layout after the touch reaches the textarea.
- Wasted space reproduced.
  The last key ended 46 px above the bottom with zero safe inset.
  `vendor/overlord/web/src/vkb.css:11` reserves at least 38 px and `web/src/ThreadPane.svelte:90` already allows for the safe inset.
  With one inset and the phone title on one line, the measured gap is 8 px and the fixture's message region grows from 264 to 344 px.
  Four lines already grew from 42 to 108 px internally on both engines.
  Engines without content sizing use a bounded scroll-height measurement on text and width changes.
- Delayed feedback reproduced with a 90 ms mouse hold.
  In `vendor/overlord/web/src/VirtualKeyboard.svelte:228–256,398–408` a letter normally waits for release so swipes and cancellation can change the result.
  The first frame was empty and the first callback seeing text came after 99.7 ms in Chromium and 100 ms in WebKit.
  `web/src/Composer.svelte:28–37,106` rebuilt the displayed text, deferred selection and persisted on every key.
  Seven letters caused seven writes.
  That count alone cannot establish how much latency storage added.

## Invariants and detection

A press must put the correct text and caret in the focused textarea by the first animation frame.
Only a resolved key may enter a draft, a Write or a Send.
The [phone checks](../../../web/tests/mobile-conversation.spec.ts) compare the range edit before release with the value, caret and focus at the first callback, including Korean syllable splitting, cancellation and overlapping contacts.
Run `npm --prefix web test -- mobile-conversation --browser=chromium --workers=1` and repeat with `--browser=webkit` after building the workspace and debug CLI.
The callback measures a rendering opportunity.
A busy host can take longer than 16.7 ms to deliver that first callback.
Physical display latency and iPhone feel remain for device assessment.

The original [keyboard tests](../../../web/tests/phone-keyboard.spec.ts) checked the final value and that Find lacked focus.
Those checks could pass with Space focused and a blank first frame.
The new checks also exercise live replies, enter and backspace, rewrap, safe inset and the same focused node without an intervening blur.

A refusal during Korean input initially produced the new syllable before the restored text because the composition offset still referred to the empty field.
Move its selection by the restored prefix and verify continued composition and reload.
Closing while a syllable was live initially saved the old body because keyboard destruction cleared the syllable before the parent's final save.
Capture the latest draft when it changes and serialize it only at the save boundary.
Verify both the storage writes and the reopened field, including late selection events after unmount.

The board shares the selection adapter and retains immediate saves.
Answer and edit inputs have a separate adapter and remain outside the latency claim.
The imported keyboard keeps its original gesture and terminal commit path.
Only conversation composers request the provisional range.
The [workspace guide](../../../web/Workspace.md) owns the user-facing draft contract.
