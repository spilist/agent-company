See [Landing](../../Landing.md) for the screen evidence and installation contract.

A successful candidate build without `web/dist/workspace/index.html` was recorded as capture downtime and offered for approval. Given a successful build, missing or malformed candidate output must block the product; browser failure must instead remain unavailable evidence. The pre-fix `missing_candidate_index_after_success` queue test observed approval with `No such file or directory`, falsifying that distinction.

The comparison reused one clone: staging copied the base output, leaving it behind for the candidate, and all build/staging errors were classified as unavailable. Thus a no-op candidate could inherit the base page and appear unchanged; absent output could be mistaken for an unavailable measurement tool. The missing invariant was that the candidate must supply its own readable page before comparison can succeed or become unavailable evidence. Moving the base output into its staged directory removes that stale source; checking candidate output before staging identifies missing, invalid UTF-8 and missing page-head output as product failures. Other filesystem and build-tool failures remain unavailable.

The producer is the completed web build; the consumer is the queue's invalid evidence record and installation fence. The focused queue tests assert no merge or installation fence for missing, stale and malformed candidate pages, and that an independent report advances. Browser unavailability still reaches ordinary approval with its reason; fresh pages still produce twelve pairs and a routine merge request. These fixtures do not prove every possible malformed HTML or runtime rendering failure; existing candidate screen rules continue to check rendered output. The base side is intentionally permitted to be unavailable. The same shared-clone boundary is covered for both sides; other build and capture failures use the existing environmental classification. No broader sibling defect is established. Independent review remains with the queue; earlier task direction capped additional worker review rounds.

## Server startup

A photographed baseline followed by a candidate server exit with status 23 reached ordinary approval with a browser environment error in the pre-fix queue probe.
Readiness depended only on output, so the capture path lost the child status and treated every failure before browser validation as missing evidence.
The earlier build and browser probes never exited between launch and readiness.

[wait_listening](../../../crates/ac-cli/src/workspace/look/server.rs#wait_listening) checks for a confirmed exit before cleanup can cause one.
The launcher reports its own failures separately.
A live process that closes its output gives no proof of exit.
The candidate exit probe checks the private status, invalid record, absent merge and installation fence, and publication of an independent report.
The baseline exit and denied launch probes preserve ordinary approval.

External review then showed that a candidate which exited just after its readiness line was still recorded as capture downtime, as was a driver that wrote part of its measurements and stopped.
After a failed key read or driver run the capture path now asks the server child for its exit before stopping it, and a written measurements file is judged even without the completion mark.
A live server with a failed connection stays unavailable.
The queue probes cover an exit before the key read, an exit before the driver and partial measurements.
The queue owns further independent review under the existing limit on worker review rounds.

## Ordering in the verification fixtures

The stale index probe failed at the integration parent assertion before checking the page.
Delaying the second report's arrival review by four seconds reproduced the mismatch.
[Arrival preparation](../../../crates/ac-cli/src/workspace/landing/arrival.rs#stage) runs independently for each report, so the third report could become eligible first.
The screen and serial order probes now share the ordinary queue setup without optional arrival adapters.
They still check exact parents, external review, and the next publication after a defect.
Separate arrival probes cover configured adapters and blocked integrations.
All 26 serial queue cases passed together.

The phone reconnect probe timed out waiting for the stale notice.
A 450 ms delay on the successful read between failures reproduced the timeout.
The board skips polls during a read, so advancing the paused clock after 120 ms could skip a required failure.
The test now waits for each state request to finish or fail before advancing the next interval.
It passed with the same delay and on three ordinary runs, including the visible reconnect action and recovery.
These delays reproduce both failure modes without establishing the exact timing of the original run.
The probes retain their consumer assertions, and the queue owns further review under the worker round limit.
