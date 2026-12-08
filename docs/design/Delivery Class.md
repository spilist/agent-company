Proposal for how automated input reaches a session without a turn per event, the decision the [first trigger](<Trigger Delivery.md#not-decided-here>) left open.
It is a proposal under design review; nothing here is implemented, and the [delivery contract](<../../crates/ac-cli/src/workspace/delivery/Delivery Contract.md>) still starts one turn per batch.

## Consumer outcome

A session that receives job results, review verdicts and reminders reads them together at a moment that costs one turn, and still starts a turn promptly for a failure or a person's message.
The commander sees on the page which input is waiting on purpose and until when, as distinct from input that is stuck.
A receiver's read of an event conversation stays the same size in its hundredth week as in its first.

## Basis

The legacy gate classified every line as urgent or informational in one table.
Urgent lines started a turn on an idle main; informational lines waited for ten idle minutes or rode on the next tool result of a running turn, and all waiting lines left in one prompt.
In the seven days before 2026-12-08 that gate passed about 2,700 lines, of which the informational and coalescable kinds were the large majority and failed units were ten.
The legacy records also show the cost of getting this wrong: a third of started turns were started for nothing, and a gate that failed open produced about 1,400 wakes.

Today the controller claims a delivery for the first unblocked pending conversation whenever the receiver is observed idle, a batch already holds every unread message of that conversation, and a delivery read returns every comment the conversation ever received.

## Proposal

Delivery class is a property of the route, not of a message: a conversation's assignment carries a hold period, zero by default.

- A conversation with a hold is claimed only when its oldest unread message is at least that old.
  Everything that arrived meanwhile leaves in the same batch, so the hold is both the deferral and the coalescing rule, and the latency bound is the hold plus the receiver's busy time.
- A conversation without a hold behaves as today, so a person's message and a failure event start a turn at once.
- A trigger chooses its class by the conversation it posts to; one host can run an urgent event conversation and a held one.
- The hold is set by whoever may assign the conversation, with the assignment, and changing it is a routing change like any other.
- The projection reports held input with the time it becomes due, so the page and `ac workspace show` distinguish waiting from stuck.
- A delivery read returns the selected messages, the conversation's first message as its standing instruction, and a bounded number of earlier messages with a count of the rest, instead of the whole conversation.

The formal change is one guard: a claim needs an idle receiver and a due conversation.
The model keeps its existing proofs, and adds that a held conversation that is not due is never claimed and that a due conversation is claimed under the same conditions as today.

## Alternatives

A class on each message would let one conversation mix urgent and deferrable input.
Every writer would then have to classify, the commander's own comments would need a default, and one urgent message would have to carry or skip the held ones in its batch; the legacy table was that classification, and it silently dropped kinds nobody had listed.

Batching inside each trigger needs no controller change.
Each trigger would then hold undelivered occurrences in its own state, the page could not show what is waiting, and occurrence identity would be lost inside a digest comment.

Keeping one turn per batch and relying on the receiver being busy to coalesce is the present behavior.
An idle receiver would start a turn for every job result, which is the cost the legacy runtime recorded.

## Not covered

Input that must reach a receiver inside a long turn stays open; a held conversation makes it less pressing for informational input and does nothing for an urgent event during an hour-long turn.
Rotation of a standing conversation is not proposed: the bounded read removes the cost that would force it.
Whether several due conversations should leave in one notification, to save turns across conversations, is left until two held conversations exist.

## First use

The second trigger would be the legacy job-completion line posting to a held conversation, with failures posted to an urgent one, observed on the installed workspace against the legacy line it duplicates.
