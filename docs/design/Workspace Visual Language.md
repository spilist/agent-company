The workspace is drawn with the design tokens of [overlord](https://github.com/corca-ai/overlord), so the board and overlord read as one product, while keeping its own whiteboards and conversations.
The restraint of the earlier passes stays as a rule about ink: ink goes to data, colour appears only where it carries a meaning, and nothing is decoration.

## Overlord's tokens

On 2026-12-09 the commander said "스타일 자체는 오버로드 UI 스타일로" and asked that overlord's design atlas and design system be used on the board too, so that ac feels like one product with overlord and not like something else that suddenly appears.
That replaces the white background of the dashboard he asked for on 2026-12-08, which the two sections after this one record; overlord is dark only, so the board is dark.
The [end picture](<End Picture.md>) places this as its step 5.

Every colour, type size, radius and control height of the page comes from `web/src/tokens.css`, which names the overlord commit it was copied from, and no component writes a colour of its own.
The first block of that file is the `:root` block of overlord's `web/src/app.css` unchanged, with the `--mono` stack of its `/ext/theme.css`, which is the one overlord gives a page that does not load its font files.
The second block names values that overlord writes as literals in its sheets, such as the selected row, the prose ink and the type sizes, each with the rule it was read from.
Overlord's Inconsolata files are not copied here, so on a device without that font the labels show in the device's own monospace face; this is the one visible difference from overlord and is the commander's to decide.
Paddings, margins and widths stay written in the components, because overlord has no variables for them.

Labels, buttons and records use `--mono` as overlord's lists and dialogs do, and text a person wrote uses the sans face and ink of overlord's Markdown view.
A button is a borderless `--surface` shape, the send action is `--accent-bg`, an input has a `--line-strong` border on `--bg`, and a post-it is a `--row` card with a hairline.
A board's heading is a `--row` band, as a machine's heading is in overlord's list.

Colour states one of these and nothing else, and each also has a word or a shape:

| Meaning | Token | Also shown by |
| --- | --- | --- |
| A person must act: a post-it that needs the reader, their decision, work waiting for a judgement, an aged interpretation | `--need` on `--need-bg` | A left bar, a bold status, the words |
| Something is wrong: a condition at attention, a refused write | `--err` | ▲ and the words |
| Link, selection, text written and not sent, input not yet covered | `--work`, `--ind-check` for the bar | Underline, outline, a dashed frame, the words |
| Done, in the journal view | `--ind-work` | The word |
| Everything else | `--fg`, `--fg-muted`, `--dim` | |

A post-it that needs the reader was red before and is amber now, because overlord marks a pane that needs its person with `--need` and keeps `--err` for failure.

Contrast was measured in Chromium on 2026-12-10 for every visible text of the specimen page and the empty board against the surface under it, by the WCAG formula on the rendered sRGB values.
The lowest pairs are `--dim` on `--sel` at 4.53, on `--need-bg` at 4.76, on `--row` at 4.91 and on `--bg` at 5.21; `--work` on `--surface` is 6.16, `--err` on `--bg` 6.58, `--ind-work` on `--bg` 7.03, `--need` on `--need-bg` 8.73 and `--fg` on `--bg` 15.21.
No pair is below 4.5, and `--dim` is not used on `--surface`, where it would be.
A disabled control is drawn at overlord's 0.35 opacity and is outside that measure.
The state colours differ from each other by at least 0.166 in OKLab distance, except `--work` and `--ind-check` at 0.092, which mean the same thing.

`/agent-company/design/` is the board's specimen page in the frame of overlord's `/design`: the tokens and type, post-its, the decision card in its four states, goal lines, condition lines, messages with written text and the input, and buttons, chips and notices, each a live component drawn from the sample records in `web/src/design-fixtures.ts`.
`?only=AREA` shows one area and `&capture=1` hides its heading, as on overlord's page.
The structure and journal views take the same tokens through `web/render.mjs`.

The page was compared with overlord's `/design`, built from that commit and served as static files, at 390 by 664, 390 by 844 with touch and 1280 by 800 by the author only; the commander has not yet judged it on a phone.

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
