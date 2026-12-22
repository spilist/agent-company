Independent review of [standing conditions](<../Board Conditions.md>) at their shipment boundary.

## Standing conditions

Two fresh read-only reviewers examined commit `9e1475e`; neither blocked.
Fresh-Eye Satisfaction: parent-delegated for both.

The failure reviewer ran the built executable against a throwaway store; the consumer reviewer built the page, took screenshots at 1280 and 390 pixels and followed the guide on a fresh store.

- A summary cut at 300 characters could end in a space, and the controller then refused the source's whole report on every round. Act Before Ship: the cut is trimmed, with a process test.
- The ten-second limit covered only the direct child: a helper holding the output held the watcher, and a timed-out check left its children running. Act Before Ship: a check runs in its own process group, the group is ended at the limit, the limit covers reading the output, and output is capped; a process test covers a helper left behind.
- A checks file the controller would refuse, such as a repeated subject, left a running process that reported nothing. Act Before Ship: subjects are checked before the first round and a refused report ends the process.
- A report time ahead of the clock was shown as fresh for as long as the clock had stepped back. Act Before Ship: a time more than two seconds ahead is shown as unknown, with a unit test.
- The age was truncated, so a row stayed fresh up to a second past its validity. Act Before Ship: the age is rounded up.
- Renewal at half validity could miss the validity when a round was slow. Act Before Ship: renewal leaves room for a full round, and a file whose rounds cannot fit twice is refused.
- The request key was unique only on one host. Bundle Anyway: it carries nanoseconds.
- Rows appearing and disappearing moved the boards. Act Before Ship: the strip is one line that counts and names what needs attention and what is unknown, and opens to the rows; the browser test compares the heading's position.
- The guide's example check reported fine when `systemctl` failed, and its removal step did not apply as printed. Act Before Ship: both corrected and run as printed.
- The roadmap and coverage lines read as if the operator's outcome were delivered. Act Before Ship: both say the legacy loop still wakes main and that nobody is notified.
- An agent was never told where conditions are. Act Before Ship: the help text and `describe` say so.
- `source` already means a preserved message identity. Bundle Anyway: the field is `session`.
- The design did not say why a reading is not evidence. Act Before Ship: one sentence.
- `since` restarts after a pass through unknown and survives a stale gap; every report is stored as a request and none is pruned. Valid but Defer: both stated in the contract and design.
- An open conversation pane covers part of the strip, as it does the goals line. Valid but Defer.
- Format characters such as a zero-width space are accepted in a subject. Over-Worry: they affect only the reporter's own rows.
- No test covers loop mode, renewal or a failed report. Valid but Defer.

The repairs after the review were not reviewed again.

The [response budget false-green review](<Response Budget False Green.md>) records the evidence required before its aggregate can claim health.
