A state request can still need the fixture server after the last reading assertion.
Release the test's gates, wait for active page routes, then close the server even if waiting fails.

## Reproduction

At 75b455bb, [reading](../../../web/tests/reading.spec.ts) line 116 read live drafts inside the state handler.
Line 168 released the image and post gates and immediately closed the fixture.
[Fixture](../../../web/tests/workspace-fixture.ts) lines 69–76 stopped the server that line 86 needed for the synchronous workspace read.
The final viewport assertion at line 167 gave no information about pending polls.
This was a test teardown defect.

A temporary [isolated Chromium probe](../../Development.md#isolated-tests) ran from web through `../target/isolated node drain-probe.mjs` with HOME `/tmp/home` and PATH `/guard:/usr/bin:/bin`.
It navigated to the fixture's state URL and held the handler just before calling show.
Stopping the server before releasing the handler produced “Workspace service unavailable” and the navigation failed with `net::ERR_FAILED`.
Starting closeRouted while the handler was held and then releasing it returned HTTP 200 to the browser.
Throwing a sentinel error and releasing the gate in finally also returned 200, closed the server and preserved the error.
Holding a poll across teardown supplied the missing timing coverage without adding a permanent test.
These observations establish the ordering hazard, not its frequency.

## Scope

A TypeScript syntax scan of route callbacks in web/tests found two other direct show calls.
The [input status](../../../web/tests/input-status.spec.ts) handler at line 146 reads state on WebKit and fetches from the server on Chromium.
Both poll gates must open before waiting.
[Report preview](../../../web/tests/report-preview.spec.ts) already waited and guaranteed cleanup, so its teardown now lives in Fixture.closeRouted.
The [keyboard tests](../../../web/tests/phone-keyboard.spec.ts) already wait for active routes.
The unchanged response in reading is computed before registration and needs no server in the callback.
Keep ordinary close available for fixtures without page routes.
Independent review focused on release order and on distinguishing successful navigation from a swallowed handler failure.

## Terminal state polls

The terminal tests in [phone layout](../../../web/tests/phone-layout.spec.ts) kept a state route active after the last assertion.
At a0d685f7, line 510 fetched live state while lines 587 and 631 could stop the server immediately.
The CI failure was `route.fetch: socket hang up (ECONNRESET)` on that GET.
The log did not record the order of shutdown and fetch.

A temporary isolated Chromium probe paused the fixture process, started a routed state fetch, began teardown and resumed the process.
Direct close reproduced `route.fetch: read ECONNRESET`.
With `closeRouted`, the browser received the expected Overlord value from the rewritten JSON.
This forced overlap detects a failure that a successful final UI assertion can miss.

The same live state rewrites in the terminal command, workspace, repository files and seat loop tests need the same drain.
Routes serving fixed responses need no server, and the phone keyboard tests already wait.
Keep the existing cleanup helper and leave fetch errors visible.
