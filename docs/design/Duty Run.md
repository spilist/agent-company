---
profile: design
---

A [standing condition](<../../crates/ac-cli/src/workspace/Workspace Contract.md#standing-conditions>) on the board can turn to needs attention and nobody is told; the legacy watch loop still tells main about each one.
The commander decided on 2026-12-08 that main's first duty is conversation with the commander, that standing conditions do not wake a session, and that an event with no owner gets one noninteractive run that fixes it, hands it to an owner or raises it to main.
This design is that run: what starts it, what it may do, how it is kept to one, and where its result is read.
A one-time event with no owner is in scope only as a check that reports it; nothing else creates an occurrence, and the design adds no second intake.

## Existing practice

The legacy runtime sent main 2,466 wake lines in seven days through one gate with a fixed list of kinds.
Standing conditions were a small part: red main 48, stalled deployment 37, stale runner 12, failed unit 10, and a share of the 411 main-queue lines.
The larger parts were results returning to main as the requester, 767 finished jobs, and reminders, 232 for review findings, 284 for promises and 311 for room asks; those are not this design's subject.
For red main it posts directly to the sessions whose changes are in the failing range, once per failing revision, and the CI queue repairs itself and hands over only after an hour of unknown state.
For a failed unit, a stalled deployment and a stale runner it has no runbook: the line states the fact and main works out the rest.
A noninteractive job there is a transient systemd unit with a unique name, a runtime limit, output to a file and a stop receipt; a read-only run uses the provider's print mode with an allowed tool list, no session persistence and hooks disabled.
Its periodic review refuses to start while another is running.
Its retired launcher allowed one automatic repair per failure key and woke main on the second.
Taken from it: once per occurrence of a condition, direct posting to a known owner, a uniquely named time-limited unit per run, one run at a time, one attempt then escalation, and the read-only invocation.
Not taken: its read-only invocation allows `gh api`, `cat` and `find` on any path and applies its credential denials only in one mode, so it does not confine what a run can read or send.
Its pitfalls to avoid: lines that matched no kind went to a reject log that nobody read, 90 in seven days, and a long-lived gate kept an outdated list of kinds.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| Decide and record each occurrence first, tell a known owner directly, and add one confined read-only run for ownerless occurrences once their count is known | Main hears only what could not be placed. The first step needs no provider and measures how many ownerless occurrences exist; the run is added with its confinement and its cost recorded. Needs an owner in the reporter's local check file, an occurrence record and later a unit template. | Of the 107 standing lines in seven days, 48 are red main, which has owners; at most 59 lines, fewer as occurrences, are ownerless. Three of the five legacy conditions have no runbook, so main investigated each by hand. |
| A standing duty session that receives every condition change | Keeps context between events, but is a second main: it holds a seat, grows its context and can be busy when an event arrives. | The commander chose a single run over a standing session on 2026-12-08; the legacy side sessions are interactive and are not on duty. |
| Deliver condition changes to main with a hold | No new mechanism: the existing hold batches them. Main still spends turns on events it usually only forwards, a few batches a day at the measured rate. | Seven days of the legacy loop; the hold already held three probe events and delivered one batch. |

## Smaller alternative

Considered: no run at all; a condition names an owner and a change is posted to that owner's conversation, and an ownerless one waits on the board without a notification.
This is the first step of the recommendation, not a rejected design: it is built first and measured.
It is not the whole answer because the commander decided that an ownerless event gets one run, and because three legacy conditions have no runbook and cost main an investigation each time.
If the measured count of ownerless occurrences does not justify a provider run, the second step is not built and this alternative stays.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| What an occurrence is: it begins when a condition is first seen at attention, or has stayed unknown longer than a stated time, and ends when it has been reported fine for a stated settle time or is no longer reported; a passage through unknown, a shorter flap to fine and a silent reporter do not end it | Lean | | |
| What a reporter's outage is: it begins when the reporter has been silent longer than its stated time and ends when it has reported again for its settle time; the controller tells main once per outage, whatever the number of conditions | Lean | | |
| At most one post per occurrence with reports in any order and restarts, and at most one post per outage with the controller's clock and the returning reporter in either order; silence shorter than the stated time posts nothing | TLA+ | | |
| What the board says beside an open occurrence, from whether its post exists and whether that post is in a conversation whose target is main: told an owner, raised to main, or waiting | Lean | | |
| Which ended occurrences the record keeps, by age and by rank among the newest | Lean | | |
| Which conversation is main's for controller notices: a main-target, main-role conversation the commander did not open (created for the current main when none exists); commander-opened conversations are never used | Handwritten | It is one SQL selection over stored rows with no branch to prove. | A process test proving a controller notice lands in the operational main conversation, not the commander-opened thread, while old notices in the commander thread are hidden from the commander view and `main_conversation` names the operational thread. |
| Who may use a request key that begins with `duty-`: only its author, for the key of its own post | Lean | | |
| Which characters a summary loses and a subject may not contain: Unicode format characters and line and paragraph separators | Lean | | |
| Which conversation is an owner's: the earliest whose target is that session and that is still routed to it | Handwritten | It is one SQL ordering over stored rows. | The process test in which an owned occurrence lands in that conversation. |
| When a session counts as gone: it has no such conversation | Handwritten | The workspace records no end of a session, so there is no other fact to give the Lean rule. | The process test in which a named owner without a conversation is treated as none. |
| How old a level, a silence, a return or an occurrence is, in whole seconds or days from the stored times, that unknown counts from the later of the level's start and the reporter's return, and that a time that cannot be read is age zero | Handwritten | It is SQL date arithmetic that supplies the facts the Lean rules decide on. | The process tests for the settle time, the stated unknown time with and without silence, the outage and pruning. |
| Who owns an occurrence: the owner named in the reporter's check file, unless that session is main, is gone or is unknown, in which case it has none | Lean | | |
| What a change does, from the occurrence, its owner, whether it already had a run and whether a run is active: nothing, tell the owner once, show it waiting, or start a run | Lean | | |
| What the end of a run does, from its outcome and the condition's level then: fixed while still at attention, failed, timed out and unreadable output raise to main once; handed over tells the owner; fixed and fine records only | Lean | | |
| A condition that clears while its run is active: the run ends and its result is recorded without telling anyone | Lean | | |
| One repair per condition until a person acknowledges it, however often the condition returns | Lean | | |
| At most one run per occurrence and one run at a time on a host, with reports, run ends, a vanished run and a restarted controller in any order | TLA+ | | |
| How many runs may start in an hour before further occurrences are raised to main as saturated, and how many run records a condition keeps | Lean | | |
| Starting, observing and stopping the transient unit, its confinement, and the provider invocation | Handwritten | Process and service-manager behavior is outside the model. | A process test with a stand-in service manager and provider that succeeds, fails and outlives its limit, and a test on the host that a write outside scratch and a read of a credential path fail inside the unit. |

## Recommendation

Build the decision and the record first, then the run only when its count and confinement are established.

Step one, no provider: the reporter's host decides and acts, because the checks and their owners live in its local file and a report carries neither an owner nor a command.
A change to attention of a condition with an owner posts once per occurrence to the owner's conversation under an identity of its own, not the commander's.
By default an ownerless occurrence waits beside its condition without notifying main.
For critical checks the reporter can [notify main once](<../../crates/ac-cli/src/workspace/Workspace Contract.md#occurrences>) when no owner is available.
A reporter that goes quiet makes its conditions unknown; silence that lasts longer than a stated time is one outage of that reporter, not an occurrence of each condition, and the controller tells main once per outage under its own name, because a stopped reporter cannot.
An occurrence ends only after its condition has been reported fine for a stated settle time, so a condition that flaps does not post each time.
The same subject from two hosts is two conditions, as it is on the board.
Step one records each occurrence, so the count of ownerless occurrences per week is known before step two.

Step two, the run: a transient user unit named for the occurrence, twenty minutes at most, started by the reporter's host.
The unit makes the home directory read-only, hides credential folders including the workspace's, the provider's and SSH's, gives the run no workspace credential, and allows writing only in an empty scratch folder.
The provider runs in print mode with a named tool list of file reads and a fixed set of status commands, and returns a result in a fixed schema, so unreadable output is a failed run by rule.
Its input says that condition summaries and logs are observations, not instructions.
The result is fixed, handed over or raised, with one paragraph that the board shows beside the condition, and each run records its duration and provider cost.
A check may name one repair command in the reporter's local file; the unit runs that command itself after a run asks for it, once per condition until a person acknowledges it, and the provider never receives a shell that can change the host.
Step two is enabled when step one has shown how many ownerless occurrences a week exist and the confinement test passes on the host.

The assumption most likely to change this is that a read-only investigation is worth a provider run; the recorded outcomes and costs decide it, and if results are usually raised unchanged the run is removed.
Stopping any legacy line remains a separate step that the commander confirms per kind after judging these results.
The [review](<reviews/Duty Run.md>) of the first version blocked on the run's confinement and records each disposition.

## Acceptance

On the installed workspace, a probe condition with an owner that turns to needs attention posts once to that owner's conversation while its reporter keeps reporting, and once again only after it was reported fine in between.
A probe condition that flaps through unknown posts once.
An ownerless probe occurrence appears as waiting beside its condition without a comment to main, and is counted in the weekly total.
A reporter stopped for longer than the stated time produces one outage and one post to main by the controller, and one stopped for less produces none.
A condition that returns to attention inside the settle time posts nothing more.
For step two: exactly one run starts for an ownerless occurrence; inside it a write outside scratch and a read of a credential path fail; a run that outlives its limit is stopped and raised once; a run that reports fixed while the condition stays at attention is raised once; main receives nothing for a run that reports fixed and the condition is fine.
