Interactive CLI sessions on hosts are the default execution substrate for both main and delegated work; explicit noninteractive execution remains available when appropriate.
This draft translates the operator's December 6 correction into a migration boundary for the [operating coverage map](<../Operating Coverage.md>).
It is a proposal for review, not an installed adapter or authorization to retire any legacy writer.

## Execution and triggers

A member has an explicitly identified provider session on a host in a tmux pane, with its own authority, workspace assignment and durable work history.
A trigger records an occurrence and delivers the relevant input to that existing session; it does not implicitly create a new model invocation on each tick.
A separate explicitly requested noninteractive run may be started for a bounded task and retains its own execution identity, result and uncertainty.
The two modes can coexist, but neither implies the other has received or completed work.
Timers and watchers remain possible sources of events; their interval is not a session lifecycle or a reason to issue duplicate instructions.
An interactive session remains useful for direct human access over tmux and SSH as well as controller-originated input.

## Existing boundaries

The inspected legacy source at `86d01ca05abb70f00c1029c936d405012d4d34e8` has different paths rather than one universal tick.
`seats/run.sh` invokes `codex exec` for a carrier attempt; `bin/main-watch.sh` repeatedly collects distinct watcher events; `bin/side_wake.py` locates an interactive pane locally or through SSH and sends a notification after screen checks.
These observations concern source paths, not a complete audit of all installed triggers or their current authority.
Current ac delivery already submits a direct native turn to an enrolled local Codex provider and retains a durable batch and uncertainty; its [contract](<../../crates/ac-cli/src/workspace/delivery/Delivery Contract.md>) does not implement tmux transport or Claude delivery.
The [live CLI observations](<Live CLI Delivery Qualification.md>) establish separate local Codex and Claude interactive turns, and an SSH input arrival without an authenticated remote model response.
They do not establish installed ac delivery over SSH.

## Required boundaries

- Bind each input to a durable occurrence, enrolled member, provider identity, host, pane and current routing generation; do not select a target by display name alone.
- Distinguish observed readiness, controller submission, provider acceptance, receiver read and useful result; tmux command success alone proves no model receipt.
- Preserve occupied drafts and interactive questions; a screen prompt alone does not prove an empty composer, and an active turn requires provider-specific handling.
- Preserve uncertain sends after lost SSH or controller responses; no elapsed-time retry may duplicate a possible submission.
- Fence routing changes and stale senders, and retain pending work across session or host unavailability without inventing completion.
- Keep the interactive session, noninteractive execution, event occurrence and work ownership separate; stopping a watcher must not silently cancel a provider turn.
- Prove and test the relevant state rules, then exercise real process, tmux and SSH boundaries including a real receiver's read and response.

## First migration candidate

Trace one existing comment trigger from its actual writer and durable state through one explicitly enrolled interactive receiver.
Record its installation, previous writer, target identity, pending and uncertain effects, and rollback before considering cutover.
Use a dedicated isolated receiver and test event first; validate both unattended delivery and ordinary human tmux access to the same session.
A local native Codex connector is existing evidence, not proof that the SSH or Claude path works.
Retire the old trigger only after observed new ownership, reconciled outstanding effects and confirmed old-writer shutdown; otherwise leave the old path active.
The exact trigger and host require an installed-state audit before selection.
