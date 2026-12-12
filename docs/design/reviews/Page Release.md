A workspace restart can change the served page without changing an open tab.
The installed revision alone cannot identify the CSS or JavaScript behind a phone screenshot.

## Detection gap

The [page](../../../web/src/routes/+page.svelte) polled workspace state, including unchanged replies, while the service worker in [sw.js](../../../web/static/sw.js) only handled its own lifecycle and notifications.
A successful state read says nothing about the loaded client.
A fresh browser capture after each installation also misses this boundary.
The [build](../../../web/vite.config.ts) now supplies the same Git revision to the initial page and the static manifest.
The [release check](../../../web/src/release.svelte.ts) compares them on the visible page independently of authentication and workspace state.
The comparison must survive a failed check and a rollback while an edit is open.
An image records the attaching client on its message, so two messages sharing image bytes can describe different releases.
See [page updates](../../../web/Workspace.md#page-updates) for the first rollout and capture limits.

## Reading position

With a long conversation at scroll position 186, the initial [browser test](../../../web/tests/phone-find.spec.ts) failed with “Expected: 186” and “Received: 215” at both 390 and 1280.
To distinguish a late image from a coordinate error, the test recorded the pane top, second message top and notice height before the update, during the notice and after reload.
At 390 the pane top went from 122 to 150.8 and back to 122.
The message stayed at 130.5 then 130.3 while the 29 px notice showed, but moved to 101.5 after reload.
At 1280 the message went from 73.1 to 72.9 to 44.1.

The [reader](../../../web/src/reading.ts) compensates for a resize in screen coordinates.
The initial restoration copied the offset relative to the resized pane, keeping the compensation after the notice disappeared.
The reader and the reload must agree on the visible line.
Restoring the message against the viewport returned both cases to 186.
The board uses its own scrollport as it has no such compensation.
Live conversations still follow the bottom, and ordinary manual navigation does not consume a saved release position.

## Checks

The phone and desktop cases wait for a notice on a real timer, withdraw the mismatch on page return, then test blur with a draft and an image and delay a real send across pointer focus loss.
Only a document request counts as a reload because replacing a history entry can emit a frame navigation too.
These cases substitute the manifest during the mismatch and return the original build after navigation.
The [source test](../../../crates/ac-cli/src/workspace/command_test/work_sources_test.rs) checks per-message attribution through the preserved work source and rejects malformed metadata.
A separate case returns 503, stalls the next check until an edit begins in Settings, then keeps serving old HTML with the new manifest.
Before the tab remembered the attempted revision pair, blur discarded the form and navigation repeated.
After the repair, blur retains the form, closing it allows one reload and further checks keep the notice until the manifest agrees.
Another case saves an edited written message and holds the conversation status response through a mismatch.
The same busy state protects a pending terminal opening and notification change, which this case does not exercise.
The tests do not establish the cause of an earlier phone layout or simulate a native home-screen process.

## Article position through a release change

At `3d0129cc`, a desktop section heading at 60 px ended up at −328 px after a version change.
A reload at the same article address should leave the reader at the same passage after layout settles.
The [release code](../../../web/src/release.svelte.ts) at lines 12–30 saved a pixel offset when it found no conversation or thread.
At lines 64–70 two animation frames determined when to restore it.
The [article](../../../web/src/WikiArticle.svelte) at lines 37–51 draws diagrams asynchronously.
The same pixel did not identify the same text in the intermediate layout, and browser scroll anchoring then kept the wrong line in view.

Frame samples showed the saved scroll of 12,873 applied before any of five diagrams rendered.
The final scroll was 13,261.
With diagrams disabled the heading still moved, this time to 492 px.
This rules out a diagram-only cause.
The reader needs a visible block and its offset within the stage while the document reflows.
Browser geometry and input belong to the existing handwritten release restoration.
The article observer stops on reader input so a later jump wins.

| Surface | Missing scope | Prevention |
| --- | --- | --- |
| [Links walk](../../../web/tests/company-stats.spec.ts) lines 159–185 | Verified a jump and Back separately from a version change | Trigger a release check after the jump and compare the heading after a diagram renders |
| [Release tests](../../../web/tests/phone-find.spec.ts) near the client release cases | Verified conversations with entry anchors | Cover the full article with a diagram in the Links walk |

The check delivered a new document before and after the repair.
The fixture heading moved from 59.94 to −168.06 px before the repair and returned to its original line afterward.
The long article replay retained the section and final scroll with diagrams enabled and disabled.
These checks cover a stable publication and viewport.
Conversation anchors and live following retain their own behavior.
Board thread restoration and navigation history have separate checks.
The same issue was not established for those surfaces.
The intersection of two previously separate walks warrants independent review.

At `c6e5cef8`, the desktop outline beside the article still counted as a bar over the text.
The first test only changed content above the heading, so both the intended anchor and a lower block moved together.
Two naturally rendered diagrams also passed on one run.
The [expanded walk](../../../web/tests/company-stats.spec.ts) at lines 174–200 holds the heading still and grows a diagram below it by 80 px.
The heading moved from 59.94 to −20.06 px.
The [position calculation](../../../web/src/release.svelte.ts) now counts only navigation overlapping the prose column.
This keeps both stacked bars on phones and excludes the desktop side column.

## Pending conversation resizes

At `77d5b48c`, the [release test](../../../web/tests/phone-find.spec.ts) at line 355 expected 186 but observed 1998 on desktop and 157 on the phone in the two attempts of [Verify](https://github.com/spilist/agent-company/actions/runs/48929328838).
The unmodified case passed 16 of 16 times in Chromium with four workers on two cores, yet failed all six runs in macOS WebKit with two workers.
Separate browser probes in a work slot with a temporary home and a PATH limited to tool and system directories reproduced both failures.

| Boundary | What the old check missed | Probe and result before repair |
| --- | --- | --- |
| [Snapshot](../../../web/src/release.svelte.ts) lines 12–30 and 123–124 | The notice could appear and blur could finish its version check before the reader handled the resize | Blur on insertion and resolve the check in the same turn. The message moved from 130.48 to 159.28 px on the phone. All six Chromium cases across both widths restored to 157. |
| [Restore](../../../web/src/release.svelte.ts) lines 56–61 and [reader](../../../web/src/reading.ts) lines 25–39 | A momentary 186 could satisfy the poll before automatic following resumed | Grow the thumbnail in the restore frame. The old height made the reader ignore the explicit scroll as a resize clamp. All six cases returned to the bottom, 1998 or 2050. Moving growth after restore preserved 186 in six controls. |

The reader must account for pending layout before the release captures the visible line and before it applies the saved position.
Synchronizing only those boundaries left four WebKit probes at 184 or 185.
The 28.796875 px notice moved scrollTop from 186 to 214 and back to 185 because WebKit truncated the writes.
Rounding the displacement equally in both directions lets withdrawal undo the shift.

Review of the first repair identified another ordering.
Scrolling up from live as the notice appeared, before the scroll event, still returned to the bottom in both Chromium probes.
The resize guard ignored the upward scroll just as it had ignored the explicit restore.
The browser can clamp a scroll to a lower maximum when the pane grows.
An upward scroll as the notice moves the pane must reach the reader even during a resize.
At 36 px above the bottom, two more probes restored to 1998 instead of 1962 when the thumbnail grew by exactly 36 px.
The saved position matched the previous live bottom, so the scroll notification looked like an unchanged value.
Synchronizing before restore updates that live bottom first.

Checking only the final maximum broke [live following](<Conversation Reading.md>) in the [keyboard case](../../../web/tests/comment-layout.spec.ts) at line 80.
Clearing a long draft and shrinking the pane by 300 px in one frame left the sent message outside the reader at all three sizes.
At 390 by 844, the pane height changed from 487 to 611 to 311 while its top stayed at 122.
The intermediate clamp moved the scroll from 2090 to 1966, above the final bottom.
The reader preserves its mode through these dock resizes and recognizes a simultaneous scroll away from the bottom when the pane itself moves.

| Rule | Lives in | Why a model cannot hold it | Remaining test |
| --- | --- | --- | --- |
| Synchronize layout before saving and round conversation shifts at both boundaries | Handwritten | DOM rectangles and scroll quantization depend on the browser | The phone forces early blur and compares the message identity, viewport top and exact scroll after layout before sending the draft once. |
| Distinguish a dock resize from a moving pane | Handwritten | Scroll and resize delivery depend on the browser | Scroll up from live during notice insertion and grow the desktop thumbnail in the restore frame. The [fixture](../../../web/tests/comment-fixture.ts) controls the two orderings separately. The keyboard case checks live following. |

The board and article use different anchors and have no conversation follower.
The live bottom and an explicit jump still belong to the reader.
The traces establish two ways to produce the observed values, without identifying the exact timing of an uninstrumented CI run or a physical phone.
