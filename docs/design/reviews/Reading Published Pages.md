The [Links walk](../../../web/Workspace.md#publish-a-conclusion) needs to test what a reader sees after opening a publication, including where a jump lands and how the reader returns.
At `991ec761`, the article occupied 1,248 pixels of a 1,280-pixel display.
Four initial badges and long status strings gave an outdated article the same prominence as the latest one.

## What the checks missed

| Surface at that revision | What passed | Required observation |
|---|---|---|
| [Reader test](../../../web/tests/decisions.spec.ts) line 242 | A minimum width rewarded longer lines | Measure both bounds and keep the phone width usable |
| [Links test](../../../web/tests/company-stats.spec.ts) lines 120–148 | Older rows had unread badges and browser Back restored the list | Distinguish the latest current article, earlier work and archive, then test the visible return link |
| [Full reader](../../../web/src/WikiArticle.svelte) lines 26–36 | A short article opened with a Boards link regardless of origin | Open a long article, jump to a section and observe the heading and active entry after scrolling |

The [server](../../../crates/ac-cli/src/workspace/server.rs) suppresses referrers.
Links supplies its origin on opening and the reader keeps that fact on the browser history entry while restoring the shareable address.
A direct address and a mention in a conversation still lead back to Boards.
The embedded Knowledge view keeps its existing controls and detailed review status.

## Checking the capture

A Playwright route intercepting every request made all five diagrams fall back to source in WebKit on macOS.
Restricting interception to the fixture HTTP origin restored all five images in the same browser on both the prior and revised builds.
The [renderer](../../../web/src/wikiDiagram.ts) decodes a local blob URL, which the catch-all fixture had refused.
Count rendered images before inspecting the section positions.
The [Knowledge test](../../../web/tests/workspace.spec.ts) separately checks a valid diagram and the intentional fallback for invalid input.
The phone walk used an iPhone profile and leaves physical Safari controls untested.
