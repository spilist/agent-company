In workspace comment b28b3ddf the commander reported a lingering hint after tapping a phone button and only the outer page moving when scrolling with the input focused.
The [phone layout](../../../web/Workspace.md#phone-layout) defines which element owns each gesture.

## Observations

At page-integration-1 revision 46eaab73 the probe ran in a worker checkout with a temporary HOME and stores, and PATH restricted to the Node and system binary directories.
It opened a long board and conversation at 390×844, tapped Message and added three lines and an image above the on-page keyboard.
The task thread holds the paired captures.

| Stimulus | Chromium and WebKit before | After |
| --- | --- | --- |
| Scroll the window by 350 px and the reader by −180 px | Both moved by the requested distances with Message focused | Window stayed at zero, reader moved by −180 px |
| Tap Send twice with separate drafts | No lingering hint observed | No lingering hint observed |
| Dispatch a touch pointer down for 550 ms and release | A 26 px Send hint remained visible in both engines | No visible hint |

The two independent scroll positions and the touch hold path were reproduced.
The precise tap sequence and exclusive routing of a native iPhone swipe remain unproven.
The screenshot shows the result on the installed phone build, which predates the more compact header and keyboard padding on the starting branch.

## Why the checks missed it

At 46eaab73, `web/src/routes/+page.svelte:479–488` confined the board to a scrollable stage only at desktop widths.
The phone document grew to 3182 px in Chromium and 3160 px in WebKit.
The viewport adaptation at lines 354–383 intentionally left that document scrollable during focus.
The sticky rail and fixed menu in `Sidebar.svelte:158–161`, the fixed conversation in `ThreadPane.svelte:140` and the file viewer in `RepositoryFiles.svelte:60,78` used different combinations of notice height, top offset, keyboard inset and page height.
The board composer sampled a CSS variable every 250 ms in `Composer.svelte:18–22,284,351`.
None of these calculations gave the covered board a reason to stop scrolling.
The old `phone-layout.spec.ts:83–147` even required window movement and sampled its position after focus without trying to scroll a focused conversation.

At `Composer.svelte:10–15,322–323,344,349` the mouse rule was guarded, but the touch timer and focus selector independently revealed the same hint.
The timer ended on release while the visible class survived.
The actions also had native titles.
The global button and primary rules in `routes/+layout.svelte:11,26` and local hover styling in Decisions, Plots, Promises, Whiteboard and Composer admitted touch hover.
The desktop-only settings contents and standalone structure diagram are separate surfaces.
The earlier `reading.spec.ts:84` sampled the hint while typing a subsequent draft and missed the held state.

## Prevention

The [layout tests](../../../web/tests/phone-layout.spec.ts) measure stage position, standalone idle geometry and system keyboard occlusion with a shifted viewport.
The [gesture tests](../../../web/tests/phone-layout.spec.ts) require room for a swipe with terminal context, safe insets, an attachment and the keyboard visible.
They check hit targets, retained focus, message movement across the focus timers, both scroll boundaries and the board position after close.
Chromium dispatches touches through the browser protocol.
Mobile WebKit uses scripted reader movement because Playwright exposes neither a swipe nor a wheel there.
Both engines check taps, a held action, disabled Send, active hover rules and a desktop mouse control.
Independent design review called for the crowded reader and preservation of hold cancellation.
Shipment review added a long written message to the same fixture and counted actual form submissions.
At 074cd4d the absolutely positioned list in `Composer.svelte:353` covered the swipe target in both engines.
The separate keyboard and written-message checks had missed their combined height.
With the list in the layout, a grid track could also cap the textarea before its CSS maximum, leaving the end of a long draft out of view.
The combined check now requires more than 100 px of reader height, three hit targets across an 88 px swipe, a fully visible thumbnail and bottom row of keys, the end of the draft in view after typing, and zero submissions on hold followed by one on the next tap.

## Delayed images and resize

At 898b18f the [reading check](../../../web/tests/reading.spec.ts) caught a regression in Chromium at 390 and 1280 px.
The delayed attachment above the visible lines never acquired a height.
In a 390 px control, changing either the shell or the frame alone from clipped to hidden overflow left the lazy image incomplete with a natural height of zero.
Changing both loaded the 260 px image and preserved the reading anchor.
The phone check also inspects the scroll offsets of these containers, the pane and the reader wrapper.
Only the message region should move.
A separate resize check observed the input bottom still at 752 px just after shrinking the layout viewport to 544 px.
The shell now takes the smaller of the layout height and the fitted height so a pending visual viewport event cannot leave it taller than the page.

## A keyboard inside a card

The later iPhone screenshot on 476dda5d showed the keys inside a decision between the answer actions and Redo, with clipped instructions and a caret over them.
At c04d266e, tapping the empty answer at 390×844 in both browsers left it unfocused and rendered the keyboard inside the reader.
Tapping Edit on a written message with the Message keyboard up and then tapping the edit field produced two keyboards.
Each editor owned its own open flag and drew its own keys.
`AnswerInput.svelte:56–68` also changed the layout on pointer down before focus settled.
`QuestionCard.svelte:121,153` put instructions into a two-line placeholder and hid only the primary composer during an answer.
That hid recovery with it.
The checks at `comment-ux.spec.ts:288–306` explicitly looked for the keys inside each edited message.
The check at `decisions.spec.ts:149–159` proved that typing and submitting worked without checking where the keys were or whether the field retained focus.

Both engines now test the actual last row of keys at the same distance from the bottom for board, conversation, answer and written edit.
The new tests also check a change from opinion to redo, a covered board edit, a lost receipt, and reading earlier lines with the opinion focused.
The report preview check covers the nested reply composer.
At 390×664 the first attempt restored the old reading anchor over the newly focused decision.
The reader ended at 413 px and the answer started at 430 px in both engines.
Letting the new focus take precedence in `reading.ts` restored the existing hit tests for the field and Send answer.
The board needed a separate end test because a successful partial scroll left the final post-it under the fixed composer.
The test scrolls to the limit and checks the hit target at the last post-it.

## Entering a written edit

At 32270bde, shipment review challenged the gap between pressing Edit and tapping the first edit field.
The list in `Composer.svelte:345–355` switched back to absolute positioning as soon as editing began.
Its 520 px maximum could exceed all remaining space above Message, and the rule putting the edit back in flow required a second tap.
With four written messages the list covered the reader in both engines.
An attached image then moved the first textarea to −53 through 10 px.
The single-item test had checked the end of the transition only.
The list now stays bounded throughout, and the test hit-checks both surfaces before changing the keyboard owner.
The first-use review also added a visible Hide keyboard action and a check that dismissing it preserves an unfinished answer.
At 84ea0c2c, using Hide keyboard during the same edit preserved the draft and Save worked, but the expanded list again intercepted the middle of the reader.
The bounded layout lasts for the entire edit, and the same hit checks run again after dismissal.

## First screen and Boards

The two dark iPhone images on 1c78cdcd show the underlying page reduced to a column, a short rail with Boards and Links both selected, and a floating New request keyboard with content below it.
At 0fa2b74 the fixed menu left the phone grid in `routes/+page.svelte` without its first in-flow item, and `Sidebar.svelte:158–161` did not anchor it to both vertical edges.
The shared frame gives the stage its own explicit grid column and the menu all four edges.
The [first-screen walk](../../../web/tests/phone-find.spec.ts) checks the full menu at twelve points, the rail foot, an independently scrolled board, unchanged width, and the bottom of the first request with an image and a stale standalone visual viewport.
The clipped menu and floating field were visible in the original images but absent from the emulated walk on e606873.

At e606873, Links → Terminals → Terminals reproduced the two selected buttons in both browsers.
`Sidebar.svelte:120–123` used the hidden page to decide whether Links was selected, even while the menu owned the screen.
Directly opening Boards reset the page and missed that combination.
The same walk showed text under the status bar because the top safe area was padding inside the scroller in `tokens.css:188–194`.
After the first repair, closing the menu with an attachment restored focus to an idle request field in `routes/+page.svelte:373–412`.
Both browsers moved Boards from 429 to 582 px between pointer up and click as the focus changed.
The tap missed.
The final walk checks one pressed view per step, recovery of Links in one tap, no unintended focus, and the following Boards tap.

Run the walk in light and dark mode with a long board, a long menu and a request attachment.
Compare the full screen above the first text and below the final key.
The simulated insets and visual viewport exercise the layout contract.
The Mac WebKit walk uses an iPhone profile without overriding the visual viewport, display mode or insets.
It reproduced the doubled selection and extra bottom padding on 0fa2b74, but the rail and keyboard both reached the bottom and the stage kept its width.
At 65e020e on the 390×664 profile, the selected Links heading was present at 763 px after reopening, below the viewport.
Explicit phone activation now reveals the heading, and the test checks its viewport intersection.
The Mac walk cannot establish what the real system keyboard, changing visual viewport, safe areas or installed home-screen mode do on an iPhone.
