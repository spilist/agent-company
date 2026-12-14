A peer can register and finish without taking its task when the initial workspace snapshot exceeds the time available for the read.
A finished reservation alone cannot distinguish a failed read from a transfer of ownership.

## Reproduction

The [launcher](../../../crates/ac-cli/src/workspace/worker/launch.rs) passes the prompt file to the CLI.
The [worker](<../../../crates/ac-cli/src/workspace/worker/Worker Contract.md>) reads the workspace before taking the task.
The controller already offered gzip, but the [client](../../../crates/ac-cli/src/workspace/client.rs) requested a plain response.
A loopback HTTP fixture served a JSON object containing a string of 21 million repeated letters in chunks of 60,000 bytes every 100 ms.
The original CLI failed with “Workspace response could not be read” after 30 seconds.
With gzip the same fixture sent 20,447 bytes and the CLI returned the complete string in about 1.5 seconds.
This measures a deliberately compressible fixture and cannot establish the link speed or cause of any historical retirement.

## Evidence and limits

The [peer process test](../../../crates/ac-cli/src/workspace/command_test/peer_start.rs) previously obtained the take basis through the commander’s local read, bypassing the peer’s first read.
It now uses the peer’s copy of the credential to read the assignment, then checks for a single sortie and the same worker’s report after release.
A late take after reassignment must leave the successor’s journal unchanged.
For a transferred task, compare the assignment and the successor’s take with the grant interval.
A later retry alone cannot explain an earlier gap.
[Worker standing](../../../crates/ac-cli/src/journal/spec/Worker.lean) allows a rested worker without a take to exit, so the reason remains unknown without a diagnostic or a recorded ownership change.

The [response tests](../../../crates/ac-cli/src/workspace/command_test/response_limits.rs) check negotiation and the decoded bound, including one excess byte.
The session inbox shares the snapshot reader and accepts plain responses.
Worker polling already uses compact facts, and writes keep their existing receipt limits and recovery semantics.
The transport change leaves assignment, retirement and the request deadline unchanged.
