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
The earlier e15b38e page left the stage column to grid auto-placement when the fixed menu left the flow.
The 0fa2b74 release already places the stage in column 2 at `routes/+page.svelte:484`.
The shared frame keeps that placement and anchors the menu to all four edges.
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
The first Mac WebKit walk used an iPhone profile without overriding the visual viewport, display mode or insets.
It reproduced the doubled selection and extra bottom padding on 0fa2b74, but the rail and keyboard both reached the bottom and the stage kept its width.
At 65e020e on the 390×664 profile, the selected Links heading was present at 763 px after reopening, below the viewport.
Explicit phone activation now reveals the heading, and the test checks its viewport intersection.
The Mac walk cannot establish what the real system keyboard, changing visual viewport, safe areas or installed home-screen mode do on an iPhone.

## Identifying the page in the photos

The server revision alone cannot identify an already open page.
The first photograph shows a numbered goal and two horizontal selection marks.
Those details match e15b38e at `Sidebar.svelte:74,132`.
The retained 0fa2b74 release stylesheet has a left selection bar matching `Sidebar.svelte:155`.
The second photo includes the per-task member and judge lines from the earlier `Goals.svelte`.
This narrows the likely page family without identifying the exact client revision or proving a cache failure.

The second Mac run used Playwright WebKit 27.2 with the iPhone 13 touch profile, screen and viewport both 390×844, in light and dark.
A disposable fixture served the retained 0fa2b74 assets, a rebuild of e15b38e and the candidate against the same synthetic data.
HOME was temporary and PATH contained Node and system binaries.
The manifest requests standalone display and `app.html:5` sets `viewport-fit=cover`.
Before layout the walk substituted 47 and 34 px for the top and bottom CSS environment values, including the direct bottom read in the old menu.
It checked the computed `--st` and `--sb` from `tokens.css:113–116`, reported standalone through both JavaScript signals and initially left the visual viewport untouched.
These inputs simulate the application’s readings, without native iOS window management or system keyboard animation.

| Observation after scrolling | e15b38e | 0fa2b74 | Candidate |
| --- | --- | --- | --- |
| Stage width with Boards open | 46 px | 344 px | 344 px |
| Width of the status row and line count of “Awaiting judgement” | 22 px, 14 lines | 320 px, 1 line | 320 px, 1 line |
| Bottom of the menu | 810 px | 844 px | 844 px |
| Selected views | Boards and Links | Boards and Links | Boards |
| Window and stage offsets after a 390 px scroll attempt on each with New request focused | 390 and 0 | 390 and 0 | 0 and 390 |
| Bottom of the composer and last key row | 844 and 774 px | 844 and 774 px | 844 and 802 px |

At e15b38e `routes/+page.svelte:417–420` let the board take the vacant 46 px rail column.
The menu at `Sidebar.svelte:144–146` subtracted the bottom inset outside the menu as well as padding the rail inside it.
Scrolling the document 148 px after scrolling the list to the end exposed the narrow text in that gap.
With Find focused and a simulated 542 px visual viewport the old menu ended at 508 px, matching the photograph.
The candidate reached 542 px and recovered to 844 on blur before the viewport recovered.
A separate attempt to tap Home while Find was still focused missed on all three builds as the rail moved during blur.
The ordered walk dismisses Find before tapping Home.
Follow-up for the phone navigation owner is to check a native Home tap during Find dismissal if that movement recurs.

## Distinguishing the keyboard cases

The walk attached its Boards capture to New request, tapped the field and checked focus and the bottom hit targets after the last 500 ms refit.
On e15b38e the first tap could also open the conversation beneath the moving field, requiring close and a second tap.
With standalone enabled, even a reported visual height of 674 px or 644 px at offset 47 left the on-page keyboard at the bottom on all three builds.
The photographed 170 px of exposed board remains unexplained in this mode.

A separate dark control disabled both standalone signals and deliberately supplied a 674 px visual viewport at offset zero on the same 844 px screen.
At 0fa2b74 `routes/+page.svelte:368–375` converted that difference to `--keyboard: 170px` and `Composer.svelte:351` lifted the fixed form.
Both earlier builds drew the form from 187 to 674 px and the final key row ended at 604 px, with board content below.
The candidate sized its whole shell to 674 px, leaving empty space below the simulated viewport.
This tests the sensitivity to the reported mode and height.
It cannot establish that the phone supplied those values or that the candidate would fill a misreported browser viewport.

The smallest useful phone observation is one screenshot of the focused request after fully closing and reopening the home-screen app and repeating the scroll with an attachment.
The Tokens button at the top of the rail distinguishes the newer page when usage is available.
If the gap persists, a single inspector sample should compare both standalone flags, inner height, visual viewport height and offset, document scroll, the fitted CSS height or keyboard offset and the form bottom.
A 170 px computed inset points to viewport sizing, while zero inset and a shifted form would implicate positioning or panning.

The earlier check supplied insets after connection, started with an artificially short viewport and measured only the stage width.
The [first-screen test](../../../web/tests/phone-find.spec.ts) now checks the real status text wrapping, menu coverage, Find focus and blur, the attached capture and the bottom hit targets with a full viewport before simulating stale sizes.
The added status row exposed a separate rounding issue in both engines.
The Links heading began at 46.516 px against a 47 px scrollport edge.
Using its existing 4 px margin as scroll margin in `Links.svelte` moved the heading to 50.516 px and preserved the full intersection check.

## Width of the phone keyboard

At 4aab5197 the [dock](../../../web/src/keyboard.svelte.ts) already handed composition to one editor at a time.
The board and Message composers drew their own keys at `Composer.svelte:83,335`, while edits and opinions could put keys inside the pane at `ThreadPane.svelte:128`.
When quotas were available, `routes/+page.svelte:450–455` put that pane in the grid column beside the rail.
The form and pane padding further reduced the width.
The bottom check at `phone-layout.spec.ts:224–229` tested the last row’s vertical position only.
At `phone-find.spec.ts:279–288` the decision check stopped at Send answer.
It missed the next control and the additional quota line that reduced the space above the keys.

In Chromium and Mac WebKit with a 390×844 standalone viewport and simulated 47 and 34 px insets, the last row ended at 802 px for every editor.
The letter rows measured 360 px on New request and New post-it, but only 314 px on Message, a written edit and an opinion.
With an extra weekly quota line, the answer actions wrapped into 98 px and Redo ended near 593 px in a reader ending at 573 px.
With the ordinary table Redo just fit.
The Linux launcher used its private home and guarded path.
WebKit used a temporary home with the pinned Node and system tools against disposable stores.

The [phone panel checks](../../../web/tests/phone-keyboard.spec.ts) now require the frame and rail to end above the shared shell row.
They measure the number, letter and bottom rows and hit both edges independently of the wrapper.
All five editors have 384 px rows with Overlord’s 3 px gutters.
The narrower attachment control preserves its accessible label and lets the three actions fit on one line.
The probe checks the entire Redo button before any automatic scrolling.
Dismissal restores the frame to 844 px.

Design review identified two other dependencies on the old placement.
Checking for nested keys no longer protects the Message reader, and the presence of a key snippet no longer distinguishes a scrolling editor from a fixed board form.
The active composer now reserves reading space and only a fixed board composer contributes its measured height above the keys.
Switching the keyboard between phone and desktop commits pending composition before moving the keys.
The isolated catalogue keeps local rendering.
An OS keyboard raised by Find still uses the separate viewport fit.

At 99ca2cd8 independent review found that opening Boards over a conversation left its keyboard below Find.
The pane exemption for a covered board at `routes/+page.svelte:124,440` kept rendering keys outside the menu overlay.
The earlier Find test checked focus on menu open but never tapped Find while the draft was hidden.
In both browsers a tap on a consonant after entering a search changed the hidden draft and left the search untouched.
Opening the menu now commits the pending syllable and suspends the panel until the editor is visible.
The [menu probe](../../../web/tests/phone-find.spec.ts) checks the covered state and types again after returning.
The panel check also requires actual buttons at both edges and checks that the rail and stage regain their previous heights.

At bc7272c0 the same stimulus through Settings changed the hidden Message in both engines.
The menu guard at `routes/+page.svelte:440` missed the Settings backdrop inside the frame.
The shared coverage check now includes Settings and the file viewer and flushes the editor before unmounting the keys.
The phone tests open both Find and Settings, edit the covering field, verify that the draft stays intact without workspace keys and type again after closing.

## Installed viewport and home indicator

An installed 390×844 page on 4aab5197 cut off Settings and the last row of keys.
The rail divider began 47 px below the top of the screen and the last row started near y808.
Even a zero bottom inset with a correctly fitted shell would leave the last row fully visible.
If the page starts below a 47 px status bar and still uses an 844 px shell, the 41 px last row starts at 47 + 844 − 34 − 8 − 41 = 808.
This explains the clipping with a working 34 px bottom inset.
The original device values are unknown.

[WebKit issue 316008](https://bugs.webkit.org/show_bug.cgi?id=316008) describes this height error in home screen apps installed without a translucent status bar.
The workspace had viewport-fit=cover at app.html:5 but lacked the installation metadata used by Overlord.
Its viewport.ts:18 selects 100vh for a standalone page without a system keyboard.
At 9bd1293d the shell at routes/+page.svelte:451 used that same unit as its ceiling.
The bottom inset from tokens.css:114 already reached the toolbar padding and keyboard dock, but both were inside an oversized frame.
The stage at routes/+page.svelte:473 also had no independent bottom clearance at rest.

The previous walk substituted top and bottom insets and gave the dynamic and large viewport units the same height.
It checked positions relative to a surface assumed to fill the screen.
With 100dvh simulated at 797 px, 100vh at 844 px and insets of 0 and 34, Chromium and Mac WebKit both reproduced local ends of 844 for the stage, 810 for Settings and 802 for the last row.
The lower 47 px fall outside that installation’s visible surface.

New installations request the same status bar style as Overlord.
Existing installations also need the shell to fit their origin.
The [shell](../../../web/src/routes/+page.svelte) caps height at the dynamic viewport plus the top safe inset, never above 100vh.
The stage reserves the bottom inset while no panel is present.
The rail and board release their clearance to the keyboard when it opens.
Find still fits to the shorter visual viewport when the system keyboard appears.
The menu and file viewer stay within the same frame.

The [phone checks](../../../web/tests/phone-keyboard.spec.ts) use an independent screen origin and require the stage and Settings to end at screen y810 and the last keys at y802.
They verify both the below-bar launch and a translucent launch with the same short dynamic viewport, including hits on the space bar and side keys.
Another check leaves the stylesheet untouched and compares the actual environment values with the visible controls and the [Settings reading](../../../web/src/ViewportReading.svelte).
Chromium supplied 47 and 34 through the browser protocol.
Mac WebKit supplied zero on both edges, which cannot establish iPhone behavior.
To distinguish a different installation, open Settings on the phone in portrait with the keyboard closed and read the single Viewport line under Client release.
