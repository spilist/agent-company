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

## Reading as the consumer

At c6260f89 a worker checking a published article saw a plain code span for `docs/Decisions.md`.
A Chromium walk of the installed build using a disposable workspace copy as commander found both occurrences linked.
Opening the first rendered the checkout document.
The worker walk found neither linked.
The probes ran in a claimed slot with a temporary home and a path limited to Node and system tools.

The [reader index](../../../web/src/readerLinks.ts) omits checkout destinations for workers because the [file endpoint](../../../crates/ac-cli/src/workspace/server/repo_files.rs) admits only the commander.
A probe counting anchors without recording the actor could therefore reject a working link.
Check the visible destination as commander and the inert reference as a worker.
A visible path alone proves neither access nor a successful read.

The same destination must identify the same repository in the document list, article and incoming links.
The [browser checks](../../../web/tests/company-stats.spec.ts) exercise a complete code title, a path with a line range, a longer ambiguous title containing a shorter name, and a path in two checkouts.
A separate [tree walk](../../../web/tests/repositories.spec.ts) opens the second checkout from Links.
Review called for both checks because a unique title fixture alone cannot expose an ambiguous whole span or a wrong repository.
The Files drawer and fenced examples remain separate.

## Exact publication paths

At 9edcabf0 the [history trial](../../../web/tests/company-stats.spec.ts) opened a checkout address instead of the earlier publication when given its stored path in inline code.
The span adapter checked only title membership before requesting the path fallback.
That skipped the exact record index and lost the revision, even though an explicit Markdown link to its ID worked.
Review exposed the gap in testing only the ID and a checkout path.
The adapter now includes exact records in the index observation and the trial follows the stored path and reads the earlier text.
Checkout paths still use the repository being read.

## Explicit relative paths

At 11dae953 the inline adapter stripped the leading `./` before the checkout resolver could use the source directory.
The second checkout trial covered a rooted span and a relative Markdown link but missed the relative span.
Opening it from a nested guide produced a root path and a 409 instead of the review text.
The [trial](../../../web/tests/company-stats.spec.ts) now follows the span and checks the rendered body and repository path.
The adapter preserves explicit relative paths for the Markdown resolver while unprefixed paths keep the checkout root.

## Returning to an activated document

A same-tab visit from Documents must return to the selected file on browser Back if the same account can still see that address.
[Review 299](https://github.com/spilist/agent-company/pull/299) identified that a pointer can open a link without focusing it.
The [phone trial](../../../web/tests/phone-layout.spec.ts) reproduced the defect at `118ae6a8` in isolated Chromium at 390 and 1280 pixels.
Run the isolated Playwright command for `phone-layout.spec.ts` with `-g 'Back restores a document'` in the built web checkout.
The launcher supplies a disposable home and restricted command path.
At both widths, calling the visible link’s native click method without focus opened the expected article.
After Back, the list showed Documents closed and the row failed the viewport check.
Ordinary pointer tests passed on the same build.

The [list](../../../web/src/Links.svelte) at line 40 of that revision captured the focused anchor, so a successful visit could produce an empty snapshot.
The [original checks](../../../web/tests/repositories.spec.ts) at lines 103–113 sampled touch and mouse clicks that both assigned focus in Chromium.
Changing only activation exposed the missing case.
The list now takes the address from SvelteKit’s same-tab link navigation and checks both the account and address on return.
A cached page also restores the row when the browser shows it again.
The two trials now observe the file in the viewport with keyboard focus.
The repository checks also exercise modified clicks and a shared file address across accounts.

The page snapshot owns the selected view, the directory disclosures own visibility, and the [reader](../../../web/src/Reader.svelte) already follows the event target for passage history.
The static Links exit still starts a fresh list.
The four phone and desktop navigation cases use the [checkout file endpoint](../../../crates/ac-cli/src/workspace/server/repo_files.rs) on Linux.
The endpoint returned HTTP 409 on macOS, where descriptor-based reads are unsupported.
On that host the [test fixture](../../../web/tests/workspace-fixture.ts) supplies HTML only for the selected file’s exact request. The listing, link activation, Back and Forward still use the application.
These checks do not establish device behavior or checkout reads on macOS.
Independent review remains useful because the result depends on browser navigation and focus behavior.

At `98acc917`, a reviewer extended each trial with a second Back after Forward.
Both widths failed on Chromium and WebKit. The first return had consumed the saved address, and Forward left the list without another click to supply it.
The list now retains a matching visit through history traversal and replaces it on the next link navigation.
The four trials check row visibility and focus on both returns. A cached page checks against the account currently rendered by that page.
