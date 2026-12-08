Independent review of the first [trigger](<../Trigger Delivery.md>) at its shipment boundary.

## Failed-units trigger

Two fresh read-only reviewers examined commit `046880a`; one blocked and one deferred.
Fresh-Eye Satisfaction: parent-delegated for both.

The failure-ordering reviewer ran the build against this host's systemd and a throwaway controller with a stand-in `systemctl`.

- One unit's error, or a key already holding other input, ended the round and hid every unit listed after it, on every round. Act Before Ship: errors are handled per unit, a key holding other input is left alone, and the process test covers both ahead of a reportable unit.
- The documented pattern `agent-company-*` cannot report a unit systemd keeps restarting, because it never rests in the failed state. Act Before Ship for the wording: help, guide, contract and design state the bound and the example pattern changed. Valid but Defer: observing restart loops, which the legacy line also lacked.
- First start reported an eight-day-old failure, and transient units escaped the per-unit limit. Act Before Ship: a limit of ten new reports per hour across units, and the guide says to clear old failures first.
- An event changes the conversation's coverage and invalidates work in flight there. Act Before Ship: guide, help and contract require a conversation of its own.
- A held failure was never reported, contrary to the help text. Act Before Ship: it is reported when the hour allows.
- Units without a failure time produced "failed (success) at n/a". Act Before Ship: they are skipped with a logged line, with a fixture case.
- A replay after restart used a limit slot and printed a receipt. Act Before Ship: a receipt older than the process is not counted or printed.
- The reported set grew without bound. Act Before Ship: it is pruned to listed invocations.
- A unit with wrong usage restarted forever. Act Before Ship: the template stops restarting on exit status 2.
- The rate limit, a stopped controller and the list-to-show race have no process test. Valid but Defer: the limits need an injectable clock.

The intent reviewer compared the shape with the legacy pipeline and followed the guide.

- The shape has no urgency, no coalescing and an unbounded read, so it does not fit the high-volume legacy kinds. Act Before Ship: the design limits the shape to rare events worth a turn and names the delivery class as the next decision.
- A trigger is not a session in the vocabulary's sense. Bundle Anyway: the contract states that an engine outside the providers names an automated source that never receives input; a separate actor kind is Valid but Defer until an event needs a field a comment lacks.
- The guide could not be followed literally. Act Before Ship: it shows registration, the credential, the assigned conversation, stopping and the legacy duplicate.
- A stopped trigger is silent, and a held report cannot carry a count. Bundle Anyway: stated in the design.
- The template name is general and its command is not. Over-Worry until a second trigger exists.
- No vocabulary entry or formal definition. Over-Worry while a trigger is only a client of an existing operation.

The parent received and read both results.
No reviewer has examined the repaired build.
