An [agy worker](<../../../crates/ac-cli/src/workspace/worker/Worker Contract.md>) could finish a direct prompt while its workspace task remained unassigned.
Login and a successful model response do not identify the process that should receive a task credential.

## Diagnosis

The [log adapter](../../../vendor/overlord/src/agy/log.rs) marks its activity estimate approximate.
Both [local pass](../../../crates/ac-cli/src/workspace/worker/pass.rs) and [peer follow](../../../crates/ac-cli/src/workspace/worker/machines/peer.rs) excluded that observation before extracting a session ID.
The resulting [standing](../../../crates/ac-cli/src/journal/spec/Worker.lean) stayed unseen even for a dedicated launch.
A log ID alone also says nothing about a draft in the interactive composer.
The previous discovery fixture stopped after checking the CLI arguments, before the first registration attempt.

## Evidence and limits

The installed CLI accepted ACP initialization, returned a session ID on session creation, accepted its current model and exited on input EOF without a model turn.
The [launcher](../../../crates/ac-cli/src/workspace/worker/agy.rs) owns the conversation through those pipes.
The invariant is that only this live launch can collect the task credential and receive the initial prompt.
Interactive observers and ordinary message delivery retain their existing certainty requirements.
An older interactive agy pane has no live handshake and remains for its operator.

The [peer test](../../../crates/ac-cli/src/workspace/command_test/agy_test.rs) follows a dedicated test process through the controller and the next reservation.
A changed child, conflicting session or duplicate observation prevents credential delivery.
A missing pane after assignment cannot release the child before exit.
The [local seat test](../../../crates/ac-cli/src/workspace/command_test/seat_tick_test.rs) exercises the other credential path.
Both use a provider fixture and a simulated pane inventory.
Neither establishes deployed login, real model tool use or uninterrupted liveness across a remote registration call.
The controller can already have committed registration when the peer detects a changed observation and withholds its local key.

## Lost registration signal

On Darwin an accepted socket inherited nonblocking behavior from the listener: a delayed reply hit `WouldBlock` and the sender saw `Broken pipe`. Explicitly switching the accepted stream to blocking before setting its existing timeout restores the intended bounded read. A second failure boundary occurs after the key is saved: the controller already considers the worker registered, so the usual registration transition does not run again. A successful key write is not evidence that the waiting child received the final signal.

The recovery keeps the existing child and uses a claim-bound record of the original task and route generations. Before signaling, a fresh worker-key read must still show the primary route, active grant, matching provider session and generations, ready phase and no take or report; the live pane and child identity are checked again. Missing or malformed binding evidence refuses recovery. The local and peer process fixtures cut the final signal and require the same waiting child to proceed; the peer fixture also withholds the signal after revocation and a mismatched generation. These fixtures simulate the provider and pane inventory. Authority and child observations are not atomic with the socket write, and no model proves that OS boundary. Revoke-and-regrant and actual generation transitions remain separate operational evidence, not claims established by those fixtures.
