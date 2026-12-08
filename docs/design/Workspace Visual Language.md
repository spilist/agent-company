The workspace uses the existing orchestration dashboard's restrained, information-first visual language while keeping its own whiteboards and conversations.
The operator requested this correction because the previous green, dotted and highly decorative treatment diverged from the dashboard they already use.

## Reference and result

The reference is the local `ceal-orchestration/analyze/orch-web` dashboard: white background, system sans-serif type, black and gray hierarchy, blue links, thin gray rules, compact rows and restrained red for actionable problems.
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
