The phone [workspace](../../../web/Workspace.md) terminal test failed with `route.fetch: socket hang up (ECONNRESET)` during a board GET.
The [terminal setup](../../../web/tests/phone-layout.spec.ts) at line 509 forwards state reads to the fixture server.
Returning from the terminal can leave a refresh in progress after the last URL assertion.
Both terminal cases stopped the server immediately, so a pending handler could lose its connection.

## Reproduction and repair

A Chromium probe routed a state GET to a child HTTP server that signaled receipt and delayed its response by 200 ms.
Starting fixture cleanup on receipt reproduced the exact reset with plain close.
With [closeRouted](../../../web/tests/workspace-fixture.ts) at line 129, the handler fetched and fulfilled the response before stop began.
This isolates a verifier defect. The CI log does not establish the exact shutdown instant.

Both callers now drain handlers before stopping the server.
The adjacent routed layout case already waits at line 466.
The fixture keeps plain close for tests without live routes. No retry or error suppression is needed.

| Surface | Missing observation | Check |
| --- | --- | --- |
| [Terminal tests](../../../web/tests/phone-layout.spec.ts) at line 587 | A successful return to the board does not imply idle handlers. | Start cleanup with a pending response and check fulfillment precedes stop. |
| [Fixture shutdown](../../../web/tests/workspace-fixture.ts) at line 122 | Server exit alone cannot establish successful delivery. | Run both terminal cases with the routed cleanup and retain Playwright route errors. |
