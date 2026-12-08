---
profile: design
---

A [standing condition](<Board Conditions.md>) on the board can turn to needs attention and nobody is told; the legacy watch loop still tells main about each one.
The commander decided on 2026-12-08 that main's first duty is conversation with the commander, that standing conditions do not wake a session, and that an event with no owner gets one noninteractive run that fixes it, hands it to an owner or raises it to main.
This design is that run: what starts it, what it may do, how it is kept to one, and where its result is read.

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
Its pitfalls to avoid: lines that matched no kind were dropped silently, and a long-lived gate kept an outdated list of kinds.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| One read-only run per occurrence of an ownerless condition, with a known owner told directly and no run | Main hears only what a run could not place. The run investigates with the tools a person would use and writes a result on the board; it changes nothing on the host unless the check names a repair the operator wrote. Needs an owner field on a check, a run record and a unit template. | The legacy runtime has no runbook for three of its five standing conditions, so main investigated each by hand; its direct posting for red main shows that a known owner needs no intermediary. |
| A standing duty session that receives every condition change | Keeps context between events, but is a second main: it holds a seat, grows its context and can be busy when an event arrives. | The commander chose a single run over a standing session on 2026-12-08; the legacy side sessions are interactive and are not on duty. |
| Deliver condition changes to main with a hold | No new mechanism: the existing hold batches them. Main still spends turns on events it usually only forwards. | Seven days of the legacy loop: 107 such lines reached main and none has a runbook that needs main's context. |

## Smaller alternative

Considered: no run at all; a condition names an owner in its check and a change to attention is posted to that owner's conversation, and an ownerless one is posted to main.
Dropped as the whole answer because most host conditions here have no owning session, so they would all reach main again.
Its first half is kept: a condition with an owner never starts a run.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| What a change of a condition does, from its previous and new level, whether it names an owner, whether this occurrence already had a run and whether a run is active: nothing, tell the owner, start a run, or wait | Lean | | |
| What the end of a run does, from its outcome of fixed, handed over, raised, failed or timed out: record only, tell the owner, or tell main once | Lean | | |
| At most one run per occurrence and one run at a time on a host, with reports and run ends arriving in any order and a run that vanishes | TLA+ | | |
| How many runs may start in an hour before further occurrences are raised to main as saturated | Lean | | |
| How many run records are kept for a condition | Lean | | |
| Starting, observing and stopping the transient unit, and the provider invocation | Handwritten | Process and service-manager behavior is outside the model. | A process test with a stand-in service manager and a stand-in provider that succeeds, fails and outlives its limit. |
| Reading the run's result from its output | Handwritten | The provider's output format is outside the model. | One recorded output of each outcome in a boundary test. |

## Recommendation

Build the single read-only run and the owner field together, in two steps.
First the decision and the record without a provider: a change to attention of an ownerless condition creates a run record and the board shows it as waiting, and a condition with an owner posts to the owner's conversation under an identity of its own, not the commander's.
Then the run itself: a transient user unit named for the occurrence, twenty minutes at most, the provider's print mode with read-only tools in an empty scratch folder, and a result of fixed, handed over or raised with one paragraph that the board shows beside the condition.
A check may name one repair command the operator wrote; the run may execute that and nothing else that changes the host.
A failed or timed-out run raises its occurrence to main once and is not repeated.
The run posts to main as an automated author, so a conversation's hold applies to it.
The assumption most likely to change this is that a read-only investigation is worth a provider run; if its results are usually raised unchanged, the run is removed and the smaller alternative stays.
Stopping any legacy line remains a separate step that the commander confirms per kind after judging these results.

## Acceptance

On the installed workspace, a probe condition without an owner that turns to needs attention starts exactly one run while its reporter keeps reporting, and the board shows the run's outcome and paragraph beside the condition.
A probe condition with an owner posts once to that owner's conversation and starts no run.
A run that outlives its limit is stopped and raised to main once.
Main receives nothing for an occurrence whose run reports fixed or handed over.
