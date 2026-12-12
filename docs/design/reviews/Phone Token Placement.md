A quota table with every cell visible could still make the [phone workspace](../../../web/Workspace.md) unusable.
When Tokens opens, the table and the controls around it must all remain reachable.

## Reproduction

At `968e0993`, Playwright WebKit 27.2 on macOS with the iPhone 13 profile at 390×844 showed the same failure in light and dark mode.
Tapping Tokens opened a rectangle from (46, 4) to (366, 140).
Hit testing at the centers of the composer and the Decisions heading returned the table in both cases.
This reproduces the report with the three account fixture, independently of the original Chromium screenshot.
The Mac probe used a temporary slot home with PATH restricted to Node 26.14.0, Homebrew and system binaries.
The task thread retains the light captures `before-390-light.png` (SHA-256 `f17c8dfe566cd06ae4629a03ffcdcc7fa5cdeed5b92f5e7302e291675abf7c34`) and `after-390-light.png` (SHA-256 `1fd8de2d23b8049e5fcace0bb2917eadc9bc61d42ff3fe7603887583a52a7e6e`).

## Cause and detection

- At that revision [Sidebar](../../../web/src/Sidebar.svelte) lines 116–118 and 156 put the folded rail’s table in a bordered browser popover.
  It took its own width and drew above the board without reserving space.
  The taller shared table made an existing overlap reach the heading too.
- [The frame check](../../../web/tests/frame-currency.spec.ts) lines 147–171 checked the viewport and the cells inside the bar.
  [The stack check](../../../web/tests/first-screen.spec.ts) lines 16–42 checked neighboring controls without opening Tokens.
  Both observations could be true while the controls were covered.
- From web, `../target/isolated node_modules/.bin/playwright test tests/frame-currency.spec.ts --output=../target/web-test-results/playwright` passed all four old tests.
  The launcher supplied HOME `/tmp/home` and PATH `/guard:/usr/bin:/bin`.
  Adding an assertion that the table ends before the composer starts failed on the same build with 140 greater than 8.
  The new check also compares both horizontal edges, checks the single divider and tests touch targets.
  Whole-screen review still matters for judging the visual hierarchy.

## Repair and boundaries

Overlord puts the bar in flow before the list with a single lower divider.
The phone uses the shared board padding and gives the table its own grid row.
At 390 the table and composer now share x=58 through 378, with eight pixels between them.
The expanded menu already places its table in flow.
The folded desktop popover is a separate, intentional interaction.

At 844×390 with a reader open, keeping the popover let the last quota cell receive taps while it obscured 82 pixels of the reader.
A separate reader column keeps both surfaces available.
Rotation to portrait places the reader below the table.
The check covers both rectangles and Escape with the conversation still open.
This second failure justified independent phone and integration reviews.

The desktop attachment square was a missing glyph.
In Chromium with a temporary home and only Node and system binaries on PATH, zero fonts for U+FF0B reproduced the earlier screenshot byte for byte.
Adding Noto Sans KR alone restored the plus.
The composer now uses the ASCII plus.
These fixtures exercise browser layout with synthetic readings.
They do not measure the native iOS keyboard, physical safe areas or live account status.

## Rule placement

| Interaction | Owner | Evidence |
|---|---|---|
| Choose the inline phone row or the existing desktop presentation | Handwritten Svelte reads viewport and panel state | Open at 390, switch panel, expand and fold at 1280 |
| Dismiss Tokens before closing a conversation | Browser events and local Svelte state own Escape and native popover dismissal | Rotation and Escape preserve the reader |
| Reveal the row and restore the previous position on immediate dismissal | CSS grid and DOM scrolling own dimensions and offsets | Open after scrolling, check full visibility and restored position |
| Project tied, unexpired minima outside the standard columns | The handwritten Overlord component shares its vendor window labels and expiry semantics with the grid. A separate Lean projection would duplicate the browser's time-dependent presentation. | Named limits tied at zero alongside a healthy weekly pie and an expired limit |

## Reader dismissal

At `e55ace82`, opening Tokens at a document offset of 33 pixels, rotating and pressing the reader’s close button left the table open at offset zero in both themes.
The Escape check exercised a different handler.
Closing the reader now dismisses the disclosure before returning focus to the note.
The [frame check](../../../web/tests/frame-currency.spec.ts) also opens from a scrolled board and checks focus, note visibility and scroll restoration without changing the viewport between opening and closing.

## Desktop WebKit

The standard weekly fixture fit at 1280, but the richer frame fixture in WebKit at `3fca9885` showed ellipses on a four-character reset and two banked dates.
The two cells needed 30 and 45 pixels and had 29 and 44.
Reclaiming five pixels from the expanded panel’s right inset kept both labels intact.
The folded desktop keyboard check now opens Tokens with Enter before checking focus after Escape.
WebKit left the button inactive after pointer activation.
The pointer path still opens the bar in the earlier folded-rail check.
All four frame tests passed in macOS WebKit with these changes.

## Terminal link and rail width

On the combined phone layout the [terminal link test](../../../web/tests/comment-keep.spec.ts) at lines 134–165 changed two inputs at once.
The [page](../../../web/src/routes/+page.svelte) at lines 408 and 455 makes room for the rail when Overlord becomes available.
The [terminal action](../../../web/src/TerminalAction.svelte) separately shows the link when the thread gains a pane.
At 390 px the owner header shifted from x 1 and width 389 to x 46 and width 344.
Its height stayed 48 px.

The old check attributed the width change to the link.
Enabling the rail alone reproduced the horizontal change while keeping the right edge, height and top fixed.
Adding the link then preserved the entire header rectangle in two isolated runs.
The test now checks each transition, the original 44 px hit target and the separation from the view buttons.
This checks browser geometry, independent of native phone behavior.
