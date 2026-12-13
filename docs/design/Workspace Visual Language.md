The workspace is drawn with the design tokens of [overlord](https://github.com/corca-ai/overlord), so the board and overlord read as one product, while keeping its own whiteboards and conversations.
The restraint of the earlier passes stays as a rule about ink: ink goes to data, colour appears only where it carries a meaning, and nothing is decoration.

## Overlord's tokens

On 2026-12-09 the commander said "스타일 자체는 오버로드 UI 스타일로" and asked that overlord's design atlas and design system be used on the board too, so that ac feels like one product with overlord and not like something else that suddenly appears.
That replaces the white background of the dashboard he asked for on 2026-12-08, which the two sections after this one record.
On 2026-12-09 he asked for a light mode beside the dark one, for fewer colours, and for overlord's font by its URL; the board and overlord then both have the two modes, and this section records how the board does.
The [end picture](<End Picture.md>) places this as its step 5.

Every colour, type size, radius and control height of the page comes from `web/src/tokens.css`, and no component writes a colour of its own.
The file holds overlord's ladder of cool-slate greys (hue 250) in its dark values, and the light mode inverts that ladder.
The mode follows the device's `prefers-color-scheme` until a person chooses one with the button beside the connection line, which cycles Auto, Light and Dark and keeps the choice in this browser; a script in the page head applies it before the first paint, so a chosen mode does not flash.
The second block of the file names values that overlord writes as literals in its sheets, such as the selected row, the prose ink and the type sizes, each with the rule it was read from.
The workspace extends that file with the spacing scale, named widths and shared layout rules below.

Labels, buttons and records use `--mono` as overlord's lists and dialogs do, and text a person wrote uses the sans face and ink of overlord's Markdown view.
A button is a borderless `--surface` shape, the send action is `--accent-bg`, an input has a `--line-strong` border on `--bg`, and a post-it is a `--row` card with a hairline.
A board's heading is a `--row` band, as a machine's heading is in overlord's list.

Overlord's Inconsolata is not copied here: when the server is told overlord's address (`AC_OVERLORD_PAGE`) the page loads `/vendor/inconsolata-3.5.1/Regular.woff2` and `Bold.woff2` from it by `FontFace` (`web/src/fonts.ts`), and the server's `font-src` is `'self'` and that one origin.
Overlord answers with a cross-origin header to the origin of its configured board (`OVERLORD_BOARD`) for those two files only.
When the font does not arrive, the text shows in the device's own monospace face of `--mono`.

Colour is reduced to three meanings, and each also has a word or a shape; everything else is a step of grey ink and surface:

| Meaning | Token | Also shown by |
| --- | --- | --- |
| A person must look: a post-it that needs the reader, their decision, work waiting for a judgement, an aged interpretation | `--need` on `--need-bg` | A left bar, a bold status, the words |
| Something is wrong: a condition at attention, a refused write | `--err` | ▲ and the words |
| The main action, the send button | `--accent-bg` with `--accent-fg` | The word |
| Everything else, including links, selection, text written and not sent, input not yet covered and done work | `--fg`, `--fg-muted`, `--dim` | A link is the ink with an underline, a selection an outline, text not sent a dashed frame, done the word |

The earlier link, emphasis and indicator colours (`--work`, `--ind-check`, `--ind-work`, `--err-bg`, `--err-fg`, `--accent-strong` and the shortcut green) are gone.
A post-it that needs the reader is amber and not red, because overlord marks a pane that needs its person with `--need` and keeps `--err` for failure.

Contrast was measured in Chromium on 2026-12-10 for every visible text of the board and of the specimen page, in each mode at 390 by 664 and 1280 by 800, against the surface under it, by the WCAG formula on the rendered sRGB values.
The lowest pair is 4.91 on the board in the dark mode and 4.53 on the specimen page, 6.15 and 5.52 in the light mode; none is below 4.5.
A disabled control is drawn at overlord's 0.35 opacity and is outside that measure.

`/agent-company/design/` is the board's specimen page in the frame of overlord's `/design`: the tokens and type, post-its, the decision card in its four states, goal lines, condition lines, messages with written text and the input, and buttons, chips and notices, each a live component drawn from the sample records in `web/src/design-fixtures.ts`.
`?theme=light` or `?theme=dark` shows it in that mode from the address alone, as overlord's `/design?theme=` does, and each page links to the other: the board's remembers the overlord address its main page last saw, and overlord's reads the board address it was started with.
`?only=AREA` shows one area and `&capture=1` hides its heading, as on overlord's page.
The structure and journal views take the same tokens through `web/render.mjs`.

The page was compared with overlord's `/design` at 390 by 664 and 1280 by 800 by the author only, in both modes; the commander has not yet judged it on a phone.

## Shared edges and surfaces

On 2026-12-12 the commander asked why the new request sat on a coloured band and Decisions left a gap on the right.
The [screen walk and regression checks](<reviews/Workspace Edges.md>) cover the same problem on the other screens.

- Use `.board-stack` for the canvas and its outer gutter, `.board-section` and `.section-title` for groups and `.board-card` for records.
  The parent supplies the available width.
  An inline composer shares those edges and lets the canvas show through.
  A dock covers scrolling content with opaque `--bg`.
- Cards and board headings use `--row`, controls use `--surface` and fields use `--bg`.
  Keep a decision’s attention stripe on the card.
  The stripe and the notice surface identify different things.
- Use `--g0` through `--g13` for padding, margins and gaps.
  The `--space-*` values cover geometry such as touch targets, thumbnail overlap and device insets.
  A width for a rail, pane, draggable note, media preview or tool belongs in a named `--width-*` token.
  Normal rows fill their container without a width limit.
  Goal cards are the exception: two or more share a wide container in at most two columns at least `--width-goal` wide and together reach both edges.

The [style check](../../web/scripts/visual-rules.mjs) reads Svelte declarations and CSS under `web/src` during web lint.
It checks backgrounds, width and inline size (including limits), padding, margins and gaps, rejects local overrides of shared tokens and keeps those properties out of inline styles.
The standalone journal and company exports and vendored controls have separate layouts.
Grid tracks, positioning, heights, styles written by scripts and the meaning of a chosen colour still need rendered review.

Use `/agent-company/design/?only=stack&capture=1&theme=dark` and its light counterpart for the live composition.
The [browser check](../../web/tests/first-screen.spec.ts) compares actual fields and records with the inner edges of their container, checks surface roles and opens the touch keyboard.
The same check keeps each decision fact row on one line at 390 and 844 even with a 32-character repository name and puts goals in columns at 1280.
Keep the desktop example wide enough to expose an accidental reading-column limit.

## Reference and result

This section and the next record the white dashboard look that held until 2026-12-09; its palette is replaced and its rules about density and decoration remain.
The reference was the local `ceal-orchestration/analyze/orch-web` dashboard: white background, system sans-serif type, black and gray hierarchy, blue links, thin gray rules, compact rows and restrained red for actionable problems.
Its desktop index and 390px mobile view are the comparison surfaces; its session and composer components supply the conversation treatment.
Do not copy its live data, Korean copy, navigation or unrelated features into this repository.

Retain the whiteboard, draggable post-its, semantic zoom, conversation, message composer, files and per-input delivery status.
Replace tinted surfaces, decorative background patterns, large serif display text, ornamental language, colored shadows and oversized empty space with the dashboard's plain typography, spacing, borders and compact information hierarchy.
Use color to distinguish links, selected controls and actionable problems; ordinary board category and message authorship do not need colored surfaces.
Use text and shape as well as color for important state.
Keep original user text, conversation identity, saved drafts and action semantics unchanged.

A lighter palette alone would leave the dominant decorative spacing and oversized headings; replacing the whiteboard with the dashboard's unrelated timeline would discard the requested interaction.
The selected approach keeps the workspace model while adapting the dashboard's actual typographic and information-density conventions.

## Second pass

On 2026-12-08 the operator asked for the dashboard's style to be followed more closely.
The dashboard was rendered from its source with hand-written sample data, because its served pages need a login, and its values were read from its style sheets.

- A board is a section under a two-pixel dark rule with a tag chip for its kind, not a bordered box; a post-it is the dashboard's card, with a red left bar when it needs the reader.
- The conversation is a full-height column beside the boards with a hairline on its left, without radius or shadow, and its tabs use the dashboard's 44-pixel tab row.
- A message is the dashboard's narrow log row: time and author on a 12-pixel line, the body at 15 pixels, hairlines between rows, a dark left bar on the reader's own lines and the source as an 11-pixel affordance.
- The composer is one row across the bottom of the page: a 42-pixel attach button, a one-line input that grows with its text and a dark send button.
- The top bar, toolbar tabs, buttons and search use the dashboard's sizes, and the view switch stays under the top bar while scrolling.

The whiteboards, draggable post-its, semantic zoom and the page's full width stay, because several boards visible together are the requested interaction and the dashboard's 880-pixel column would remove it.
The page was compared with the rendered dashboard at 1280 and 390 pixels by the author only; the operator has not yet judged it.

## Verification

Use the same realistic existing-thread fixture at desktop and 390px mobile widths, with a completed task, latest-input status, reply, open conversation and composer.
Compare screenshots and actual visible bounds against the local dashboard reference, including scrolled card, title, status, selection, conversation, input and image attachment; count visible conversations in the same populated board before and after.
At narrow and short viewports, combine attachments and an unconfirmed-submission notice, and check focus, pane bounds and scroll reachability while the composer changes height.
The conversation pane and notice must reserve the actual dock height rather than a fixed estimate.
Exercise overview, working and evidence views, dragging and previously saved positions, keyboard navigation, long labels, unconfirmed submissions, offline status and file navigation with the existing browser suite.
Check that prior saved note positions remain within the board and do not newly overlap after any geometry change.
Do not create a new user message merely to inspect the installed real thread.
Readability in a browser emulator is not human acceptance or physical-device qualification.

The [independent specification review](<reviews/Workspace Visual Language Specification.md>) and [implementation review](<reviews/Workspace Visual Language Implementation.md>) preserve their original findings and bounded follow-ups.
