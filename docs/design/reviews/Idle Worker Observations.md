A delayed first observation could tell main that a worker was idle after the same session had resumed.
The [worker contract](<../../../crates/ac-cli/src/workspace/worker/Worker Contract.md#idle-after-taking-work>) now requires a receipt for the completion before its alert can be admitted.
That gives a concurrent pass a completion it can close even when the provider omits the timestamp during work.

## Reproduction

At `b6b00d88` the isolated process fixture registered a local worker, took a task and dated the take thirty minutes before the check.
The only native completion was 1,400 seconds old.
The tests used a temporary home, a private loopback session service and the workspace CLI, controller, SQLite store and delivery loop.
Given a running take, when a matching working session supersedes an idle observation before claim, main should receive no stale alert and the worker should receive no input.

1. Hold the first idle response while another pass on the same service observes working without a completion.
   Releasing the response left one pending alert and the simulated main received “was observed idle”.
2. Hold the first alert command instead, past the eight-second client timeout.
   A working pass saw no pending alert.
   Submitting the delayed command as the same worker then succeeded and main received the alert.
   Serializing callers until the client returns would still allow this order.
3. With one alert pending, return a newer completion on a working pane and then an empty listing.
   Main received the older alert even though the first read had already identified its successor.

## Cause and detection

Line numbers refer to `b6b00d88` under `crates/ac-cli/src`.

| Surface | What escaped | Smallest check |
|---|---|---|
| `workspace/command_test/worker_helpers.rs:137–149` | The resumption check began with an existing alert. | Change the pane to working between the first eligible reading and confirmation, then replay the original reading. |
| `workspace/worker/outcome.rs:196–212,223–241` | Undated work could close only a known completion, and an unsuccessful reread could discard a newer one. | Check which timestamp persists after the reread disappears. |
| `workspace/operations/notice.rs:219–236` | The controller accepted a late first alert without an open observation. | Try an alert for a newer, unrecorded completion and check refusal alongside an accepted matching control. |
| `journal/spec/Worker/Observation.lean:16–23` | Monotonicity allowed every first stage at a later timestamp. | Require an observed receipt at exactly the same timestamp for admission. |

The missing invariant was that a completion must be visible to a competing pass before it can authorize an alert.
The [transition rules](../../../crates/ac-cli/src/journal/spec/Worker/Observation.lean) now stage a new candidate before confirmation.
The controller checks the transition again against its current receipt inside the command transaction.
An accepted observation alone has no text to deliver.

## Checks at both ends

The [supervisor](../../../crates/ac-cli/src/workspace/worker/outcome.rs) recorded the new timestamp even when the next sample was missing, approximate, older or from a different session.
Replaying a timed-out observation left no alert, and the late alert after closure was rejected as superseded.
The target had zero pending alerts and the worker had zero inputs before a separate control message reached main.
A later eligible completion reached main once with the matching message ID.
The [local process check](../../../crates/ac-cli/src/workspace/command_test/worker_opencode_test.rs) failed with one pending alert on the original code and passed with zero after the repair.
It keeps two passes in an existing fixture without a timeout or a second test suite.

The proof of `confirmed_alert_iff` combines the session, time and receipt conditions for one step.
Allowing direct first alerts, requiring equality at twenty minutes or skipping the dated working observation each broke a proof.
Generation, freshness and the Lean to Rust sample comparison check the executable guards.
The process checks cover provider decoding, persistence and the final recipient beyond those guards.

Both the local pass and the peer tick use the same repair.
The [delivery selector](../../../crates/ac-cli/src/workspace/delivery/store/selection.rs) and [scheduled check](../../../crates/ac-cli/src/workspace/schedule/premortem.rs) already consult the current episode.
The peer fixture verified that the report ID survived restart and superseded the idle text even when the pending count stayed at one.
OpenCode limits intentionally keep their own episode key and priority.
Independent review of the timing and delivery paths was warranted because command acceptance and delivery can occur after a client has returned.

These checks establish behavior for the supplied observations.
An undated working pass cannot close an unknown completion, and a later matching idle confirmation may still qualify it.
The evidence does not establish independent provider scans, live terminal behavior, a delivery deadline or recall after claim.

## Peer response check

At `e02b3ef6`, full verification and the isolated two-host test both failed at `command_test/peer_routes.rs:125` with “the small answer means what /state meant”.
All five earlier facts matched.
The [peer endpoint](../../../crates/ac-cli/src/workspace/worker/machines/peer.rs) also returned the current owner's engine, take, route authority and idle receipt at lines 148–158.
The peer uses those fields to evaluate the sample at lines 240–252.
The earlier comparison assumed a fixed response across all phases and rejected the added evidence.

The [fixture](../../../crates/ac-cli/src/workspace/command_test/peer_routes.rs) now checks the entire response against the existing state read and the known initial receipt.
Returning the conversation left the take in place with route authority false.
The successor's independent grant also left that flag false.
The other states in the fixture, including a report that retained the take ID, had only the earlier fields.
Changing assignment alone into route authority in the sample broke the repaired comparison.

Independent review also identified a gap in the [two-host check](../../../crates/ac-cli/src/workspace/command_test/peer_start.rs) at lines 222–226.
Inserting the successor's take into both replies to the prior session passed the byte comparison across unrelated growth.
Checking the prior owner's expected facts against the same response caught that fault without another request.
The peer timeout experiment separately observed the open receipt, its closure through the next peer tick, refusal of the late alert and delivery of the next completion alone after restart.

## A take while the state response is in flight

At `5b8e0a40`, holding the state response after the pane read exposed another way to exit a working session.
In the local process fixture, the controller returned a reported task and the same worker took a revision before the response reached the pass.
The still idle pane received one `/exit` and the pass wrote the exit marker while the revised task was running.
Holding a ready response across the first take had the same effect.

The [retake check](../../../crates/ac-cli/src/workspace/command_test/worker_opencode_test.rs) at lines 160–173 read the state only after the new take.
The [pass](../../../crates/ac-cli/src/workspace/worker/pass.rs) at lines 23–24, 59 and 241–278 trusted the first state response through exit.
The [standing rule](../../../crates/ac-cli/src/journal/spec/Worker.lean) at lines 275–306 decides on the supplied facts and cannot establish their freshness across HTTP.
The peer [take check](../../../crates/ac-cli/src/workspace/worker/machines/host/retire.rs) already bars a reported peer from taking work again.

An ordinary local exit now reuses that module's indexed task lookup before either sending input or marking exit.
With both held responses the pass refused the stale decision, sent no input to any target and retained the unmarked slot and credential.
The next pass saw the current take and a fresh report then permitted exactly one exit.
The existing OpenCode fixture replays the earlier response to detect this fault without a timed wait.
The local read and external input remain separate operations, so the check cannot cover a later take or recall an input already sent.

## A first take before cleanup

At `0a1f2b33` the same delay affected a peer exit and both paths for release and pane close.
The fixture held a ready reply until the controller had committed the first take with a live grant and the conversation still assigned.
An idle peer received one `/exit` and an exit marker.
With no pane, local and peer release returned the conversation, revoked the grant and reset the running task to ready.
In a separate pass after an earlier accepted exit, both paths attempted two more inputs to close the pane.
The local pass also returned the running task's conversation.

The [standing rules](../../../crates/ac-cli/src/journal/spec/Worker.lean) at lines 275–305 and 335–340 describe the supplied facts.
The [local pass](../../../crates/ac-cli/src/workspace/worker/pass.rs) at lines 309–358 checked the pane or live agent before cleanup without checking for a new take.
The [peer](../../../crates/ac-cli/src/workspace/worker/machines/peer.rs) at lines 210–219 and 305–347 relied on its first reply.
The [controller](../../../crates/ac-cli/src/workspace/worker/machines/host.rs) at lines 320–338 checked the host and departure evidence on release.
Neither pane identity nor a prior exit marker establishes that the worker still owes no report.

The local pass now reuses the indexed task check before returning any conversation.
The peer rereads its own compact facts before exit, close or release.
The five held replies and three peer rereads with a simulated HTTP 503 all left the same worker record, slot token, key, grant, take, route and marker intact.
There were no new input attempts or launches.
After a fresh report the fixtures completed cleanup, preserved that report and returned the route to main.
The checks cannot prevent a take after the final read, including while a peer reply is in transit.

## Which message survived

At `0a1f2b33` the [peer test](../../../crates/ac-cli/src/workspace/command_test/peer_start.rs) at lines 418–423 counted one notice both before and after report.
Selecting the idle notice in place of the report only while the worker still held the conversation passed that test.
The simulated recipient observed the wrong message ID.
The [same fixture](../../../crates/ac-cli/src/workspace/command_test/peer_routes.rs) now acknowledges the exact report and checks that no notice remains before release.
The same fault left one pending and failed the check.
