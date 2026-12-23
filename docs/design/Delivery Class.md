Proposal for how automated input reaches a session without a turn per event.
The [delivery contract](<../../crates/ac-cli/src/workspace/delivery/Delivery Contract.md#readiness-and-selection>) owns the implemented rule; one held batch has been [observed](#qualification) on the installed workspace, and no trigger with real volume posts to a held conversation yet.

## Consumer outcome

A session that receives job results, review verdicts and reminders reads them together at a moment that costs one turn, and still starts a turn promptly for a failure or a person's message.
The commander sees on the page which input is waiting on purpose and until when, as distinct from input that is stuck.
A receiver's read of an event conversation stays the same size in its hundredth week as in its first.

## Basis

The legacy gate classified every line as urgent or informational in one table.
Urgent lines started a turn on an idle main; informational lines waited for ten idle minutes or rode on the next tool result of a running turn, and all waiting lines left in one prompt.
In the seven days before 2026-12-08 that gate passed about 2,700 lines; about 41% were urgent kinds, mostly queue state and room asks, the rest could wait, and failed units were ten.
The legacy records also show the cost of getting this wrong: a third of started turns were started for nothing, and a gate that failed open produced about 1,400 wakes.

Today the controller claims a delivery for the first unblocked pending conversation whenever the receiver is observed idle, a batch already holds every unread message of that conversation, and a delivery read returns every comment the conversation ever received.

## Proposal

Delivery class is a property of the conversation, not of a message: a conversation carries a hold period, zero by default.

- A conversation with a hold is due when its oldest unread message is at least that old, or when any unread message was written by a provider session or the commander.
  New arrivals do not move the oldest message, so steady input cannot postpone a batch, and a person or an agent who writes into a held conversation is not made to wait.
  Only identities registered as automated sources are held.
- Everything that arrived meanwhile leaves in the same batch, so the hold is both the deferral and the coalescing rule, and the latency bound is the hold plus the receiver's busy time.
- A conversation without a hold behaves as today, so a failure event starts a turn at once.
- Among a receiver's due conversations, those without a hold are claimed first, then the one whose unread input is oldest; informational input never takes the idle moment from urgent input.
- An automated source chooses its class by the conversation it posts to; one host can run an urgent event conversation and a held one.
- The hold is stored on the conversation and set by whoever may manage it, through an operation that leaves the route generation alone.
  Reassignment and a successor's binding keep it, and retuning it does not make a delivery in flight stale.
- Due is a fact the controller computes from its own clock when a connector polls, like current routing; a poll that finds nothing due records only its observation, as a busy poll does.
- The projection reports held input with the time it becomes due, and reports a blocking attempt in preference to it, so the page and `ac workspace show` distinguish waiting on purpose from stuck.
- A batch holds at most fifty messages, oldest first, and the rest leave in the next one.
- A delivery read of a conversation that is not a task returns the selected messages, the conversation's first message as its standing instruction, and a bounded number of earlier messages with a count of the rest.
  Task conversations keep the full read until what depends on it is checked.

The formal change is one guard: a claim needs an idle receiver and a due conversation.
The model keeps its existing proofs, and adds that a conversation that is not due is never claimed and that a due conversation is claimed under the same conditions as today.
It needs a schema change for the hold, a held state in the input-visibility model, and a due time on pending input.

Held input needs a connector that is polling when the hold ends.
The terminal and Codex connectors poll continuously.

## Alternatives

A class on each message would let one conversation mix urgent and deferrable input.
Every writer would then have to classify, the commander's own comments would need a default, and one urgent message would have to carry or skip the held ones in its batch; the legacy table was that classification, and it silently dropped kinds nobody had listed.

Batching inside each automated source needs no controller change.
Each source would then hold undelivered occurrences in its own state, the page could not show what is waiting, and occurrence identity would be lost inside a digest comment.

Keeping one turn per batch and relying on the receiver being busy to coalesce is the present behavior.
An idle receiver would start a turn for every job result, which is the cost the legacy runtime recorded.

## Not covered

The proposal carries the informational legacy kinds: successful job results, non-urgent promises and reminders, about half of the gate's volume.
It does not carry the urgent high-volume kinds, queue state and room asks, for three reasons that are each a later decision.

- Input that must reach a receiver inside a long turn stays open; the legacy runtime attached both classes to tool results, and an urgent line here waits for the turn to end.
- Some kinds are only true for a while: a queue line is replaced by the next tick's line for the same head, and a room ask can be answered before it is read.
  They need a subject key under which a newer unread message supersedes an older one, and the source remains the place that revalidates; neither is proposed here.
- An urgent claim does not carry held input along, so a failure and a held batch for one receiver cost two turns where the legacy runtime spent one.
  Listing a receiver's other pending conversations in the notification would close this and is left until the first held conversation shows the cost.

Rotation of a standing conversation is not proposed: the bounded read removes the cost that would force it.

## Review

A fresh read-only design reviewer examined commit `e3e52f6` against the model, the code and the legacy runtime, and blocked it.
Fresh-Eye Satisfaction: parent-delegated.

- A person's comment in a held conversation would wait the whole hold. Act Before Ship: non-automated authors make the conversation due.
- A hold on the assignment would bump the route generation on every retune, stale deliveries in flight and fall out of successor binding. Act Before Ship: the hold lives on the conversation with its own operation.
- A due held conversation could take the idle moment from urgent input. Act Before Ship: conversations without a hold are claimed first.
- Held and blocked would look alike. Act Before Ship: a blocking attempt is reported first.
- The bounded read capped context and left the batch unbounded. Act Before Ship: fifty messages per batch, and the bound applies to non-task conversations only.
- A session served only by the Claude Code wake hook had no poller when a hold ends. Act Before Ship: stated as a precondition, which ended when that hook was removed.
- The basis overstated the informational share: about 41% of gated lines were urgent kinds. Act Before Ship: the basis and scope now say which kinds are carried.
- Supersession by subject, revalidation and carrying held input with an urgent claim are needed for the urgent kinds. Valid but Defer: named under Not covered with their reasons.
- The due rule cannot starve, and wall time does not disturb replay because an unsent poll is never stored. No change.

One reviewer examined the design.
The implementation follows the amended proposal, with a Lean definition of due, its proofs and process tests.

Two fresh read-only reviewers then examined the implementation, commit `eb813e6`; one passed it for installation with repairs before first use and one deferred.
Fresh-Eye Satisfaction: parent-delegated for both.

- A stored time that cannot be read failed every poll for that session, in held and unheld conversations alike. Act Before Ship: conversations that never wait skip the clock, and an unreadable time is due; a process test covers it.
- All thirty actions resolve to the same capability as the hand-written table the generated mapping replaced, and a hold by a session without manage authority was rejected. No change.
- The migration from schema 8, idempotent restart, the batch limit with a person's message beyond it, receipt of only the batch and urgent-first ordering were run and held. No change.
- The receiver was not told that a held batch is automated events, and the read showed later unread input. Act Before Ship: the read marks the standing instruction, stops at the batch, counts what is not shown and says how to treat the batch.
- The bounded read still returns coverage for the whole conversation. Bundle Anyway: the receipt instruction says so and names the full read.
- The page did not show a hold although the proposal said it would. Act Before Ship: the conversation's delivery panel shows when held input is due.
- Direct authors are a list of provider engines, so a new agent engine would be held. Bundle Anyway: one list now serves polling and directness, and the contract states the rule.
- A held conversation with a person's message sorted behind unheld ones. Act Before Ship: direct input sorts with unheld input.
- Held input can wait behind steady unheld input, and a cleared hold keeps its history only in receipts. Valid but Defer: stated in the contract.
- The guide did not say which conversation to open, how to verify or undo a hold. Act Before Ship: added.

No reviewer has examined these repairs.

## Qualification

On 2026-12-08 release `c2b2dc9` was installed on the workspace after a stopped-writer backup at `backups/before-holds-20261208T022623Z`.
The store moved from schema 8 to 9 with the row counts of every earlier table unchanged, the integrity check passed, no stored comment time was unreadable, and all four connectors resumed.

A standing conversation was opened on the enrolled Codex pane's session with a hold of sixty seconds, and a probe process that posted each failed systemd user unit once, since removed, was pointed at it.
Three probe units failed within half a minute and were posted as three events at 02:27:49Z.
With the receiver observed idle, the projection reported three pending messages due at 02:28:49.458Z and nothing was claimed.
The connector claimed one delivery of three messages at 02:28:51.369Z and submitted it at 02:28:52.533Z; the Codex session read the batch, recorded its receipt at 02:29:01.031Z and named the three units in one turn.

This is one held batch from one automated source to one receiver.
Direct input in a held conversation, urgent input beside a due held conversation, a batch above fifty and the page's due time were exercised only in process tests, and no source with real volume posts to a held conversation yet.
The probe process was stopped and its failed units cleared afterwards.

## First use

On 2026-12-08 the commander set the direction this rule now serves: main's first duty is conversation with the commander, standing conditions belong on the board without waking a session, and an event without an owner gets one noninteractive run.
The failed-unit process that produced the batch above was removed under that direction, because it woke a session for a condition.
A hold remains for automated input that does belong in a session's conversation, such as one summary per review round.
Remove the hold and its table if no conversation carries one once the board conditions and the single-run duty exist.
