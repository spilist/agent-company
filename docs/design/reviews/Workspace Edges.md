The [workspace visual language](<../Workspace Visual Language.md>) now gives neighbouring records one gutter and separates cards, fields and controls.
The commander’s 2026-12-12 screenshot in comment `0bf45179-a587-457e-af4c-11fa77d09bd0` showed a tinted request band and a short decision card.

## Reproduction and cause

Given a populated board, opening it at either width should put the request field and neighbouring rows on the same edges.
On installed revision `7a7895f`, `ac workspace look` reproduced both symptoms at 1280 and the extra inset and band at 390.
The desktop stage had 908 px available after its gutter.
The card used 720 px, leaving 188 px on the right.
The stage itself reached the right gutter, ruling out the navigation rail as the cause.

1. At that revision `web/src/Composer.svelte:192` gave every composer the colour, inset and rule of a dock.
   The field sat another 8 px inside the stage.
2. `Decisions.svelte:111,131–132`, `Goals.svelte:38` and `Waiting.svelte:101,103` independently capped six record variants.
   A narrower phone hid the cap.
3. The previous visual language explicitly left widths and spacing to each component.
   Even the wrong band used an approved palette token.
4. All twelve installed captures passed the existing checks.
   `web/look.mjs:108` measured overflow, which cannot detect unused space.
   The 570 px frame in `web/src/routes/design/+page.svelte:102` hid the cap.
   The missing checks were a shared declaration policy and a populated wide composition measured against its parent.

Legacy `analyze/orch-web/src/lib/ui/Composer.svelte:80` and `src/lib/board.css:7` use opaque white on white for docked controls.
Keep that separation only when content can move underneath.
Ceal runs mounted atlas checks in `.github/workflows/ci.yml:148` and `scripts/ops/atlas-browser-smoke.ts:9–12`.
The AC atlas now mounts a full stack alongside the isolated examples.

## Walk at 1280 and 390

| Screen | Observation and treatment |
| --- | --- |
| Level zero, repository and links | The same request band and capped Decisions recurred on all three. Reuse the stage gutter, card surface and group rhythm. Goals, changed questions, other actions, waits and owed replies also fill the column. |
| Decision detail | List fields and conversation fields used different surfaces. The opinion prompt and short formatted questions could clip on a phone. Share field styling, size to content and only shorten a question with an expansion control. |
| Goal and whiteboard | Nested composers carried the same band. Keep the dashed new-note boundary and use the card surface for ordinary notes. Draggable notes retain their placement width. |
| Post-it and conversation | The dock had an 8 px inset beside a 12 px body inset. Align them and keep the dock opaque. Retain the authorship stripe and the attention state. |
| Files | Search used a 10 px inset beside 12 px header and row insets. Align them. The drawer has its own width because it overlays the board. |
| Navigation and atlas | Rail dimensions repeated across components. Share them with the grid. Preserve selected rows and group headings. Show the actual first screen at full width in the atlas. |

## Evidence

The installed build served a disposable copy for each walk.
For the candidate, Playwright fulfilled static requests from the slot’s `web/dist/workspace` while API requests still went to the disposable server.
All twelve captures in each walk passed the existing rules.
The field, decision, goal and waiting row shared x coordinates 356–1264 at 1280 and 58–378 at 390.
The composer was transparent over the canvas, the input matched the canvas and the card used the row colour.
The atlas also exercised both colour modes and the opaque phone dock.
These are Chromium observations on emulated viewports.
No installation or physical phone judgement was made.

The worker ran negative controls in its slot under `.worker/scratch` with a temporary home and a path limited to the Node toolchain, `/usr/bin` and `/bin`.
The web lint command exited 1 with nine diagnostics including a nested 720 px maximum, a literal background, 17 px padding, logical properties and inline styles.
The browser test separately failed on a capped Decisions parent (right edge 752 instead of 1248), a capped stack (688 px usable width) and a composer painted with the valid `--row` token.
The unmodified fixtures passed.
The two independent design reviews required these rendered checks because checking private literals alone misses role errors.

First-screen images are attached to the workspace task `ws-work-visual-rules-20261212` with these SHA-256 identifiers.

| Capture | Installed | Candidate |
| --- | --- | --- |
| level0-1280x800.png | 53c53b63ebbebc2f218468847839ce4ef3e693f4691303320dfcc7a0b09c943c | 476d7039991f46fc851a1f88813922392c910d565aa0ac9652a0740697f221e6 |
| level0-390x844-touch.png | 1bc0392a788c3c3ac1e5de3756a49f9e12bf2334470b0a3f0c2bdfad47d2918b | 7a74d21ec237c779d1e9047799962a93618587917fd8d390383644c2290fc274 |

## Keyboard and recovery checks

Review of `7c60cd3` identified two states the original comparison missed.
The visual review passed the reported first screen and raised the draft overlay.
The enforcement review deferred pending a desktop keyboard check.
Both concerns reproduced.

- At 1280 the keyboard changed the atlas input edges from 32–1248 to 44–1236.
  The keyboard class was active even when the media query left the form inline.
  Apply the dock inset only with fixed positioning and check the edges again after the keyboard opens.
- After deleting a draft at 390×664 the absolutely positioned Undo status showed conversation text underneath it.
  Only the inline composer should show its surroundings through it.
  Paint the overlay with the pane background and verify that colour during deletion in `comment-layout.spec.ts`.
  A second capture over the same long scrolled message confirmed readable text.
- A stack limited by the existing 880 px welcome token passed the original minimum-width assertion, and a row-coloured opinion passed the composer check.
  The browser now checks the parent’s right edge and opinion field colour.
  Replanting the two changes separately failed on unused space and field background respectively.

The first-screen captures above precede these keyboard and overlay corrections.
All four resting atlas images had identical SHA-256 values after the corrections.

## Compact board notes

A two-line title on a 140 px note left the footer 6.77 px beyond the visible button.
The header measured 22.19 px against an assumed 22 px.
The larger cost came from two reserved empty delivery lines using 39.59 px on a note with no message.
The board now measures the header through grid layout and omits empty delivery space on compact cards.
The conversation keeps its reservation, and a card with delivery information still renders it.
The [board check](../../../web/tests/whiteboards.spec.ts) measures the footer against both the content and note edges for one-line and two-line titles.
The [delivery checks](../../../web/tests/input-status.spec.ts) cover cards with a pending message or a long waiting reason.
