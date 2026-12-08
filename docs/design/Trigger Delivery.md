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
  After a restart it applies the still-failed invocations again and receives their original receipts, which it tells from new reports by their time.
- An occurrence whose key already holds other input, from an earlier wording, another conversation or another trigger identity, is left alone and logged.
  An error for one unit never hides the units listed after it.
- One process reports at most three new failures of one unit and ten in all per hour.
  Held failures are reported when the hour allows if they are still failed, and the limits are process memory, so a restart admits more.
- Units still failed when the trigger first starts are reported once; clear ones nobody needs with `systemctl --user reset-failed` first.
- Only a unit resting in the failed state with a failure time is an occurrence.
  A unit systemd keeps restarting is never listed as failed, and a missing unit file or an abandoned scope has no run that ended; the legacy line had the same bounds.
- Events go to a conversation of their own.
  Every comment changes a conversation's coverage, so an event in a working conversation would invalidate an open question or a proposal there.
- Unit patterns are required, so an installation states which units it owns.
- Host execution is a systemd user service from a [template](../../deploy/agent-company-trigger@.service), as for the connectors.

This shape is accepted for events that are rare and always worth a turn.
It is not yet the shape for the legacy runtime's high-volume kinds: a delivery read returns the whole conversation, each batch starts a turn, and nothing coalesces or holds informational events.

## Alternatives

A dedicated event operation and actor kind would let the page and rules distinguish events from session comments by type.
It needs a formal model change, a schema migration and web changes before one event has been observed, and the existing comment already carries the actor, the idempotent key and the delivery path.
It becomes worthwhile when an event needs a field a comment lacks, such as urgency.

A shell script calling `ac workspace apply` from a systemd `OnFailure=` hook would need no polling.
It reports only units that declare the hook, so a unit nobody annotated fails silently, which is the case this trigger exists for.

Porting the legacy watch loop and gate table whole would migrate every line kind at once.
Its sources depend on legacy state files and writers that are still live, and the migration rule requires each trigger to be traced and observed separately.

## Not decided here

The next decision, before a second trigger, is the delivery class of automated input: whether it starts a turn now or waits for the receiver's next turn, where that is recorded, and how a standing event conversation is bounded or rotated.
Input that must reach a receiver inside a long turn also remains open; the legacy runtime needed both, and most of its volume could wait.
A trigger that stops is silent: its errors and held counts reach only its own journal, and it cannot report the controller it posts through.
A held failure's later report cannot say how many were held, because the body must stay fixed for its key.
The legacy failed-unit line in the legacy watch loop stays active: nothing is retired, and both may report the same failure to different receivers.

## Qualification

On 2026-12-08 the first build ran against this host's systemd user manager and an isolated controller.
A transient unit made to fail was reported once at 02:01:00.772Z; a second run replayed the same receipt and added no comment.
After `reset-failed` and a second failure the new invocation was reported as a second comment, and both were pending for the assigned session.
The [review](<reviews/Trigger Delivery.md>) then found that one rejected occurrence hid later ones and that units without a failure time were reported; the repaired build is covered by its process test.

Release `a27881f` was then installed and the trigger ran as `agent-company-trigger@probe` against the installed workspace with the pattern `ac-trigger-probe-*`.
A transient unit was made to fail; the trigger posted its event at 02:08:13.803Z into a conversation opened for events and assigned to the enrolled Codex pane.
The pane connector claimed the delivery at 02:08:16.505Z and submitted it at 02:08:17.678Z, and the Codex session read the event, recorded its receipt at 02:08:27.141Z and named the unit, with no keyboard input.
This is one event from one probe unit; the probe service was stopped afterwards, no pattern for real units is installed, and the limits, a restart with units still failed and a stopped controller remain unobserved on the installed workspace.
