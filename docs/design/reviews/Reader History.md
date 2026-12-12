A reader history entry owns the last passage the reader could see.
Loading a file again must leave that passage intact until readable content is present.

## Detection and repair

The first [browser checks](../../../web/tests/company-stats.spec.ts) passed on ecf5361c.
Two independent reviews challenged what they exercised.
The interrupted return trial then reproduced all six failed observations in one isolated Chromium run.

| Surface at ecf5361c | Missed observation | Smallest check and repair |
|---|---|---|
| [History](../../../web/src/Reader.svelte) lines 29–32 | The first trial delayed a fresh visit only. On a second Back during a refetch the loading screen overwrote the saved passage. Forward put the link at 457px instead of 130px. | Hold a returning file request and go Back again. Only mounted readable content may replace a passage. |
| [References](../../../web/src/readerLinks.ts) lines 95–111 | The first trial followed a listed path and stopped at the first nested document. The scanner skipped a public path outside the document list and URL splitting lost a section. | Check an inline path under web and follow the intake review from [State ownership](<../../adr/State Ownership.md>). Preserve the section for initial placement and prefer a saved visit on return. |
| [Records](../../../web/src/ReaderRecord.svelte) lines 18–32 | The article trial checked ambiguity in isolation. A second title index counted archived revisions and omitted documents. The conversation lost a unique title and its backlink and linked an ambiguous title. | Put both cases in the same message and check both directions against the article index. |

The repaired browser trial passed with the earlier edition present, the target heading in view and the original document offset restored.
The file response alone cannot prove placement.
The reader reuses the [release alignment](../../../web/src/release.svelte.ts) for late layout changes.
The Files drawer keeps its own directory history, and the board keeps its existing conversation links.
Hidden components remain outside the file service.
The reviews prompted an additional browser trial because the original checks did not distinguish a first visit from a return.

## Repository context

A second checkout containing the same document path exposed a separate assumption in the path adapter.
Only one of three references opened before the repair.
The trial now checks the checkout and path for inline code, prose and relative Markdown, then reads the distinct contents through the file service.
The inline path trial also distinguishes a public file outside the document list from a hidden path and a symbolic prefix.
A single uppercase letter followed by a slash in inline code is treated as shorthand.
An explicit Markdown link can still name that directory.
