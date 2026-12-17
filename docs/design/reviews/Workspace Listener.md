One server owns one listener from the time it selects a port until it stops.
A client using a published marker must reach that server, including after a port change.

## Missing link

In the previous [server](../../../crates/ac-cli/src/workspace/server.rs) at cdb81a12, the port in the readiness message came from the listener (lines 213–216).
The marker came from the requested address (lines 97, 133–134, 289).
The two could disagree because the controller initialized its journal, published markers and started work before binding (lines 78–162).
A successful bind to port zero left clients trying to reach port zero.
A refused bind came too late to prevent writes.

The [command fixture](../../../crates/ac-cli/src/workspace/command_test/serve.rs) selected a port, released the socket and then launched the child (lines 49–50, 223).
Another process could take the port in between.
A process-wide mutex held through startup queued even unrelated stores, and the fixture tried up to twenty launches (lines 43–48, 243–258).
Neither step could reserve the port for the child.

A second defect appeared on restart.
[Publication](../../../crates/ac-cli/src/workspace/delivery/hook.rs) named a reply route by endpoint (lines 42, 74).
A different port added a second route for the same store and conversation.
The [reader](../../../crates/ac-cli/src/workspace/reply_config.rs) correctly refused the ambiguity (line 40).
Ownership had to survive a change of address.

## Interrupted publication

A temporary variant deleted the old route before publishing its replacement.
Two live stores had claimed the same thread. One stopped and came back on a different port.
Killing the returning process between removal and publication left the other store as the only choice.
A CLI without an endpoint or credential override accepted a synthetic reply there. A directory lock alone could not protect the gap after process exit.

The store now publishes a complete file first.
The same interruption left three records and the client refused to choose.
Restarting on the same fixed port cleared the prior port and retained both stores' claims.
After explicit disambiguation the intended store received one answer and the other received zero.
Skipping the startup check when the new file already matched left the obsolete route in place and failed that same probe.
Ordinary refreshes still skip an unchanged route.

## Reuse by a different store

In the first repair at 5563a94e, the [publisher](../../../crates/ac-cli/src/workspace/reply_config.rs) checked ownership when retiring previous ports (lines 130–162).
It still removed an unwanted route by endpoint alone and replaced a wanted route at the same name without checking its owner (lines 85–117).
[Marker cleanup](../../../crates/ac-cli/src/workspace/delivery/hook.rs) used the same endpoint assumption (lines 23–38).
A port can change hands while the original store still has a claim.

Two synthetic stores with distinct sessions shared a conversation in an [isolated runtime](../../../tools/isolated.rs) with private HOME, PATH and loopback.
With both routes present, the CLI refused to select one.
After the first store stopped, an empty controller bound its port.
That erased the first claim and marker, and the CLI delivered one answer to the second store.
Restarting the second store on the first port reproduced the same result through replacement.
Both cases now preserve the first store's files and record zero answers in either store.
The empty controller starts and the competing publisher refuses the collision.

Preserving both files can hide a reader defect because ambiguity alone prevents selection.
After a refused restart, a single link to the other route, a linked conversation directory or a copy of the other record under the first filename each redirected one answer.
Checking the directory, regular file and endpoint digest before selecting the only entry prevented all three sends.
The digest checks consistency.
Authentication still uses the credential.
The [CLI check](../../../crates/ac-cli/src/workspace/reply_command.rs) now refreshes a competing controller and exercises a misnamed single record.
The [marker check](../../../crates/ac-cli/src/workspace/command_test/hook.rs) distinguishes a stale local marker from one left by a different store on the same port.
Both existing checks failed with the earlier publisher and passed with the ownership checks.

## Check the two ends

| Boundary | What passed before | Smallest distinguishing observation |
| --- | --- | --- |
| Startup | A child could exit on a busy port after creating the journal, hook flag and two keys | Hold the port in another process, then count these four paths. The count fell from four to zero. An existing store stayed unchanged. |
| Marker | A client given the printed address could read the board | Use the same key with the marker after binding port zero. The read failed before and succeeded after the change. |
| Reply | The [owed reply check](../../../crates/ac-cli/src/workspace/command_test/hook.rs) exercised just one address | Restart the bound store before Stop. With the previous port held separately, Stop warned of a disabled gate and the CLI refused the reply. After the fix Stop blocked and the CLI recorded one answer. |
| Isolation | Independent launches succeeded in sequence | Hold one fixture between spawn and reading readiness. The other fixture previously failed to read its own board within three seconds. With independent startup it read the board in 185 ms while the first fixture was still held. Both responded after release. |

The fixture now consumes only its own child's loopback address and nonzero port with the configured origin and mount.
A malformed announcement failed immediately. A line of progress every second still failed after ten seconds.
Both cases reaped the child and kept its diagnostic.
With identical child stderr, both failures originally printed the same exit signal and message (5563a94e, command fixture lines 224–250).
The fixture now reports invalid readiness, an expired deadline and stdout closing before readiness separately.
With twelve simultaneous listeners, all twelve authenticated reads succeeded and all twelve crossed keys failed.
A fixed address with a separate browser origin worked across restarts. A different origin was denied.

## The client must accept the address

At 514628dd the [server](../../../crates/ac-cli/src/workspace/server.rs) accepted any IP loopback address (lines 65–68).
The [client](../../../crates/ac-cli/src/workspace/client.rs) sent credentials over HTTP only to `localhost`, `127.0.0.1` or `[::1]` (lines 209–218).
The fixture always used 127.0.0.1, so a successful bind could still leave a main unreachable.
On 127.0.0.2 with both fixed and kernel-assigned ports, the marker matched readiness and an authenticated HTTP read succeeded.
The CLI rejected the address, Stop did not block and the store recorded zero answers.

Startup now applies the client's existing URL check to the bound endpoint before initializing the journal.
Both alias launches exited before readiness and named the supported addresses.
The four tracked paths stayed absent on a fresh store and all twelve files matched on restart.
The client still refused an older server on that alias.
Browser origin checks remain separate.
On `127.0.0.1` and `[::1]`, fixed and kernel-assigned ports worked through Stop, reply and retry.
Restarting on `[::1]` retired an earlier owned alias route and kept the other store's bytes.
Stop warned while both stores claimed the conversation.
After separation it blocked until the reply, and a retry left one answer in the intended store and zero in the other.

## Related boundaries

- Same layer. Startup also used to discover an invalid proxy user ID or unreadable page policy after four writes. Both rejected inputs left zero of the four paths after preflight. The store lock file may still exist.
- Caller. [Captures](<Capture Reply Routes.md>) keep separate runtime directories. Browser fixtures that require a known origin across restarts retain that constraint.
- Specialization. A blocked publisher failed promptly. A symlink, an incorrect digest, a foreign host and malformed credential paths survived.
- Similar timing. Tests that deliberately connect to a closed port still depend on nobody reusing it before the refusal. This startup mechanism cannot promise that outcome. The verification maintainer owns the follow-up and should check the observed endpoint if a refusal assertion fails.

The original duty and authorization rules still decide who owes a reply.
Filesystem ownership, socket assignment and the installed executable require observation.
The design review exposed the restart gap and restricted retirement to conversations being published or recovered for this store.
Power loss, unrelated stale files, hostile runtime edits and concurrent older publishers that ignore these locks remain unverified.

## Cost

In one instrumented Linux run, 609 starts spent 14.71 seconds in total waiting for the mutex across twelve threads.
That sum includes overlapping waits.
On the same eight logical CPUs with eight test threads the workspace command suite took 271.52 seconds before and 269.80 seconds after.
Both runs passed 390 tests with three ignored.
The timing pair preceded the [fixture login](../../../crates/ac-cli/src/workspace/command_test/identity.rs) refactor.
That helper builds the same three test accounts and allowed seven exact-line publication exceptions to be removed.
One pair measures those runs only. The controlled pause establishes independence.

Restricted evidence file `listener-probes-1218.tar.gz`, SHA-256 `de71cf10309487de47476fff135d11343b518e382f613600281c8c9d041adfe2`.
