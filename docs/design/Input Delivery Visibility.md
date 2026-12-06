The workspace must show what happened to the operator's latest input without confusing that input with the linked task's completion.
The [delivery contract](<../../crates/ac-cli/src/workspace/delivery/Delivery Contract.md>) owns the actual receipt and retry state; this change is a read-only projection of that state.

## Observed problem

An actual user submitted a comment with an image to a conversation attached to an already-completed task.
The existing Main received and acknowledged the input and replied, but the user reported seeing little reaction.
The retained observation shows that the card's `Complete` describes the old linked task while per-input delivery is buried under Work & evidence.
The user reported their experience; the retained record does not establish exactly what their browser displayed at each moment.

## Consumer behavior

On the post-it and in Conversation, show the latest commander-authored message's delivery state separately from any linked task status.
Prefix the task label with `Work` when both appear, so `Work · Complete` cannot be mistaken for handling the new message.
No new form, provider wake, database write, task, assessment or automatic retry is introduced.
Keep the full delivery evidence and manual recovery in Work & evidence.

For the selected message, project only the currently assigned session and current route generation:

| Evidence | Visible message state |
|---|---|
| No assigned session | No receiver assigned |
| Current receiver has acknowledged that exact message | Read by that session |
| Current matching attempt is uncertain and message is not acknowledged | Delivery uncertain; inspect evidence |
| Current matching attempt is retryable and message is not acknowledged | Retry authorized; not yet read |
| Current matching attempt is submitted and message is not acknowledged | Notification accepted; not yet read |
| Otherwise | Waiting to send |

An attempt matches only when its thread, session and current route generation match and its immutable message list contains the exact message ID and digest; the comment projection exposes that digest as `source.snapshot`.
Use the last matching current attempt in the controller-projected row order, not a timestamp sort; older or stale routes cannot assert current delivery.
A receiver's explicit acknowledgement is stronger than provider acceptance and survives a late or uncertain submission observation.
The recorded acknowledgement is that receiver's assertion of reading, not proof of comprehension, work, an answer or task completion.
When no commander-authored message exists, do not invent a message status.
If the workspace is disconnected, mark the displayed delivery state as a last observation, not a live status.
A later agent reply is rendered as its own actual message; neither a busy heartbeat nor a provider receipt is a reply.
Update both visible surfaces on the next successful existing workspace observation, including after submission, without navigation or reload; this does not promise receiver latency.
When an unclaimed input has no observed connector or its last observation is unavailable, show that neutral explanation next to its status without claiming present liveness.

## Blocked and locally unconfirmed input

A new message can wait behind an earlier unresolved delivery on the same route even when that earlier batch does not contain the new message.
Show the new message as waiting behind the earlier attempt, identify whether that attempt is submitted, uncertain or has a late-acceptance recovery conflict, and provide a visible route to its existing delivery evidence.
Use `pending.blocked_by` and the matching attempt rather than guessing a blocker from the most recent message.
A retryable attempt with a native ID is a recovery conflict requiring inspection, not merely an authorized retry; show the conflict even if a separate acknowledgement proves some input was read.
Preserve an exact message's true read assertion separately from a route-level conflict, and never call the newer message submitted because an earlier batch was submitted.
A current retryable attempt with a native ID remains a route-level conflict even if no unread-message `pending` row exists.

A locally saved submission whose HTTP receipt is still in flight or unknown is not yet a confirmed workspace message.
For a pending `comment`, bind the local indication to its saved actor and explicit thread; show sending while its request is in flight, or receipt unknown after an ambiguous response, and identify any older committed status as the last saved message.
A pending new `discuss` cannot be attached to a not-yet-confirmed thread; retain the existing global saved-submission indication instead.
Do not claim provider delivery or create another submission for this local input; existing identical-key recovery remains authoritative.
A definitive rejected request clears pending under the existing client contract and reports the rejection; navigation, disconnect and reload must preserve an unresolved saved request without assigning it to the wrong conversation or actor.

## Contract and verification

Define the finite message-status decision once in Lean and generate the shared frontend predicate and reference wording from that definition.
Prove no unassigned recipient is shown as having read; for an assigned recipient, acknowledged input cannot be shown as merely sent or uncertain; and unacknowledged input cannot be shown as read.
Frontend fact assembly binds exact IDs, session and current generation; it remains a tested adapter rather than a proof of transport or model behavior.
Render provider-neutral acceptance wording in the existing delivery detail, including older Codex attempts.

At actual workspace/browser boundaries, reproduce a new input on an accepted task and observe the visible card and Conversation status before receipt, after provider acceptance, after uncertain send, after receiver acknowledgement and after a separately posted reply.
Also test no owner, stale and reassigned routes, more than one input and attempt, disconnect/reload, previously acknowledged messages and the absence of a connector.
Exercise a later message behind an earlier submitted, uncertain or conflicting attempt, including a late acceptance after retry and a newer attempt with the same timestamp.
Exercise held, lost and rejected workspace submission responses, same-key retry, navigation and reload, asserting the local unsaved input cannot inherit the old message's read status.
Control server observations in a real browser to demonstrate both surfaces update on the next successful poll without reload.
Exercise desktop and mobile without clipped labels or reliance on hidden Work & evidence, and assert no duplicate send or acknowledgement from rendering.
Inspect the real user's existing thread after installation without posting a new input; the visible old work and its preserved answer must remain unchanged.
The user has not accepted a change merely because a technical observer saw it.

The [independent specification review](<reviews/Input Delivery Visibility Specification.md>) and [implementation review](<reviews/Input Delivery Visibility Implementation.md>) preserve original verdicts and their dispositions.
