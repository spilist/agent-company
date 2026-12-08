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

## Step one shipment

Two fresh read-only reviewers examined commit `f3ef1eb`, the first step without a provider; the model reviewer blocked and the operator reviewer deferred installation.
Fresh-Eye Satisfaction: parent-delegated for both.

Both confirmed one post per occurrence across restarts of the reporter and the controller, a flap through unknown, owner routing and the bounds, and the model reviewer ran the TLA+ model over 141,451 states.

- A reporter down for hours that returned fine ended its occurrences untold. Act Before Ship: silence past the stated time is one outage per reporter, the controller tells main once per outage under its own name, and outages are counted apart from conditions.
- Main's earliest conversation is a stale thread on the installed workspace. Act Before Ship: the conversation on main written to most recently is used and shown as `main_conversation`.
- Four flaps between fine and attention gave four posts. Act Before Ship: an occurrence ends only after fine has been reported for a settle time.
- The post omitted what was observed. Act Before Ship: the check's summary line follows the sentence that the post is an observation, quoted as data.
- An occurrence for a condition already at attention began at the upgrade, and one begun as unknown and told at attention said it had stayed unknown. Act Before Ship: it begins at the condition's `since`, and the text follows the level at the time of telling.
- Installation would post every condition already at attention into main at once. Act Before Ship: the guide says to name owners and set a hold on `main_conversation` first, and that the legacy loop still wakes main.
- An occurrence that never ends passed every proof and the model. Act Before Ship: theorems state that settled fine and absence end it, a model check requires that nothing stays open after either, and the contract says that in the model the request key alone carries the once-only checks.
- Decisions were handwritten outside the placement table: the age of unknown, pruning, the owner or main classification, when a session is gone, and a dropped subject ending an occurrence. Act Before Ship: pruning and classification are Lean rules, silence no longer counts toward a condition's unknown, and the remaining handwritten selections and facts have table rows.
- The page said waiting after main was told and nothing for a told owner. Act Before Ship: the server gives the words and the page renders them.
- The minimum interval was lowered from five seconds to one without a reason. Bundle Anyway: kept, and the contract states why it is safe.
- Two reporters on one credential, a foreign actor taking a post's key and a delayed report were unstated. Bundle Anyway: the contract states each.
- Pruning, an occurrence with nowhere to go, an owner without a conversation, the outage post and the settle time were untested. Bundle Anyway: process tests added.
- Any registered identity can comment in any conversation; the reporter needed no grant, and with its credential a reviewer posted into an unrelated conversation, shown under the reporter's name. Valid but Defer: this predates the change and belongs to the workspace's authority model; owner main, revisit before a second host or an untrusted reporter is enrolled.
- A per-source sequence check would close the out-of-order report. Valid but Defer.

## Re-review of the repair

One fresh read-only reviewer examined commit `a9057f2` and blocked.
Fresh-Eye Satisfaction: parent-delegated.

The reviewer confirmed that `controller` is a reserved name, one post per outage across restarts, the settle time, an occurrence beginning at `since`, and the model baselines.

- A comment by another session that took an outage's key made every clock tick fail, left the outage unrecorded and refused the silent reporter's later reports. Act Before Ship: a key held by another author leaves the outage recorded and untold without an error, the author is part of the key, and a Lean rule refuses any `duty-` key that is not the actor's own.
- One comment by an unrelated session moved `main_conversation` to a stale thread without a hold. Act Before Ship: only the commander's writing chooses it.
- Silence counted toward a condition's unknown time, contrary to the contract. Act Before Ship: unknown is measured from the later of `since` and the reporter's return.
- Down, back and down gave three outage posts in twenty seconds. Act Before Ship: an outage ends only after the reporter has been back for the settle time.
- Format, line-separator and paragraph-separator characters passed through a summary. Bundle Anyway: removed where a summary is read and where it is stored, and refused in a subject.
- The outage model passed with a reporter that never ends its outage, and `kept` passed its theorems with either bound alone. Bundle Anyway: the return is driven from the generated table with that variant failing, and a theorem guards both bounds.
- An outage that ends before main has a conversation is never told. Bundle Anyway: stated in the contract.

The second repair was read by the parent and not reviewed again.
