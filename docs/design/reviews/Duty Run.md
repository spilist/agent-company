Independent review of the [duty run design](<../Duty Run.md>) at its design boundary.

## Duty run

One fresh read-only reviewer examined commit `9ca5303` and blocked.
A second reviewer was not used: the other fresh context at this boundary reviewed the [original statements design](<../Original Statements.md>) written in the same change.
Fresh-Eye Satisfaction: parent-delegated.

The reviewer verified the legacy counts, red main's once-per-revision posting, the job unit shape and the single-flight review against the legacy runtime.

- The read-only invocation taken from the legacy runtime allows reads of any path and network calls, so a run that reads injected text could read and send credentials. Act Before Ship: the design no longer takes that invocation; the unit confines reads and writes, the run has no workspace credential, and acceptance requires a write and a credential read to fail.
- A run that reports fixed while the condition stays at attention told nobody. Act Before Ship: the end-of-run rule takes the level then and raises it.
- An occurrence was undefined: one check timeout restarted `since` and bought a second run, and a repair could repeat on every return. Act Before Ship: occurrence identity is a Lean rule that a passage through unknown does not end, and a repair runs once per condition until acknowledged.
- A second unit failing under one subject changes no level. Valid but Defer: owned by the check's author, who can report units as separate subjects; the design does not change how a subject is chosen.
- Who executes and on whose word was unstated, so an owner or command carried in a report would let a reporter direct the controller. Act Before Ship: the reporter's host decides and acts from its local file, and an owner that is main, gone or unknown is no owner.
- A dead reporter, lasting unknown and one-time events were outside the trigger. Act Before Ship: lasting unknown is an occurrence, and a one-time event is in scope only as a check that reports it.
- The numbers do not support a provider run: at most 59 ownerless lines in seven days. Act Before Ship: the first step is built and measured alone, the run is enabled on its count and its confinement test, and each run records outcome and cost.
- No rule for a condition that clears during a run, and the raise did not say which conversation and hold apply. Act Before Ship: both stated.
- Unreadable output could be mapped to failed by the model. Bundle Anyway: the run returns a fixed schema and the rule maps unreadable output to failed.
- Acceptance did not observe flapping, a stopped reporter or a false fixed. Act Before Ship: added.
- "Dropped silently" was inexact. Bundle Anyway: the legacy gate logs rejects that nobody reads.

The revised design was not reviewed again; its implementation boundary takes two reviewers.
