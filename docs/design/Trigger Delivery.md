The first non-human trigger owned by ac reports a failed systemd user unit as input to an assigned session.
It follows the accepted rule that [ac owns scheduled work and watch events](<../adr/Company and Conversations.md>) and the migration rule that [a trigger records an occurrence for an existing session](<Interactive Runtime Migration.md>).
It builds on [workspace delivery](<Workspace Delivery.md>) and adds no controller behavior; the [workspace contract](<../../crates/ac-cli/src/workspace/Workspace Contract.md#triggers>) owns the runtime boundary.

## Consumer outcome

A unit the company depends on fails while nobody is watching.
The session responsible for that host receives one message naming the unit, its result, the time and the command that shows its log, and starts a turn when it is idle.
The commander sees the same message in the conversation, marked as an automated event from a named trigger, with its delivery and receipt state.
The same failure is never reported twice, and a unit that fails repeatedly does not flood the session.

## Legacy basis

The legacy runtime read `systemctl --user list-units --failed` every fifteen seconds inside its watch loop and printed one line per unit and failure time, at most three per unit per hour, for units it owned.
A single gate table classified that line as urgent, and an in-process plugin started a turn on the main session or attached the line to the next tool result of a running turn.
That watch loop produced ten such lines in the seven days before 2026-12-08, against 855 job-completion lines and 481 review and queue lines.
The failed-unit line was chosen first because its source is one deterministic host read with a native occurrence identity and no dependency on jobs, GitHub or the room.

## Decision

A trigger is a process that observes a host fact and applies one `comment` per occurrence to a named conversation with its own registered credential.

- The trigger is registered as a session with an engine that names its source, here `systemd`.
  The existing rules then hold without change: its comments are not the commander's, carry no human-origin provenance, can cite no intent, and deliver to the session the conversation is assigned to.
- The occurrence is the systemd invocation that failed.
  The request key is derived from the invocation identity and the comment body from properties fixed for that invocation, so the controller's existing replay rule makes a retry, a process restart and a duplicate trigger harmless.
- The trigger keeps no durable state.
  After a restart it applies the still-failed invocations again and receives their original receipts.
- At most three new failures of one unit are reported per hour by one process; further ones are counted on its error stream.
  This limit is process memory, so a restart can admit up to three more.
- Unit patterns are required, so an installation states which units it owns.
- Host execution is a systemd user service from a [template](../../deploy/agent-company-trigger@.service), as for the connectors.

## Alternatives

A dedicated event operation and actor kind would let the page and rules distinguish events from session comments by type.
It needs a formal model change, a schema migration and web changes before one event has been observed, and the existing comment already carries the actor, the idempotent key and the delivery path.
It becomes worthwhile when an event needs a field a comment lacks, such as urgency.

A shell script calling `ac workspace apply` from a systemd `OnFailure=` hook would need no polling.
It reports only units that declare the hook, so a unit nobody annotated fails silently, which is the case this trigger exists for.

Porting the legacy watch loop and gate table whole would migrate every line kind at once.
Its sources depend on legacy state files and writers that are still live, and the migration rule requires each trigger to be traced and observed separately.

## Not decided here

Every comment in an assigned conversation starts a turn when the receiver is idle, so this trigger suits only events worth a turn.
Input that may wait for the receiver's next turn, and input that must reach a receiver inside a long turn, remain open; the legacy runtime needed both and most of its volume was the first kind.
The legacy failed-unit line in the legacy watch loop stays active: nothing is retired, and both may report the same failure to different receivers.

## Qualification

Not yet observed against the installed workspace.
