The independent reviews block implementation release of the Muse peer-delivery draft until its identity, ownership and consumer boundaries are concrete.
The [candidate contract](<../Muse Peer Delivery.md>) retains the limited local observations and the original review findings below.

| Reviewed subject | Perspective | Verdict | Finding and disposition |
|---|---|---|---|
| `4e6f686d2abfec1f20ef5dcb35a8b348bec0e570` | `/root/muse_peer_intent`: original journey and scope | block | Separate the new message from completed work, fence interactive and noninteractive ownership, bind actual sender and target bytes, and permit isolated prototyping before requiring production evidence. Act Before Ship: the revised candidate names these boundaries and links the implemented input-visibility contract. |
| `4e6f686d2abfec1f20ef5dcb35a8b348bec0e570` | `/root/muse_peer_state`: identity and failure ordering | block | A reused provider UUID fails to fence a process incarnation; per-thread claims do not bound a shared process queue or aliases; old tabs and arbitrary external effects are not fenced by a new schema or a prompt. Act Before Ship: require effect-boundary incarnation protection or quiescence, incarnation-wide ownership, compatible old-client projection and effect-time authority checks. |

A bounded follow-up found that receiver acknowledgement cannot retire a still-active sender, a route A → B → A can revive an old actor and basis, and an accepted native queue entry may outlive both sender exit and separate message acknowledgement.
The parent added explicit sender quiescence, source route and incarnation fencing at ac effects, and independent native queue resolution; the original blocks remain preserved.
The intent reviewer passed `d841fb7` for an isolated prototype only, with old-client truthfulness retained as a production condition.
The state reviewer passed the bounded native-queue correction at `9a64761` and the combined contract at `26e9d78` for an isolated prototype; the review did not establish an actual provider fence, queue observability, compatibility or production readiness.

The state reviewer also requested a frozen probe digest; the candidate binds the verified 22-file manifest.
The reviews support the local research direction only, not actual ac-to-Muse delivery, remote transport, production operation, a rollback drill or human acceptance.
The parent has not treated the revised prose as resolving the empirical provider fence; delivery remains unavailable until the contract's promotion evidence exists.


At `e4293f3`, both independent lenses passed the bounded local queue observation: an admitted message ID and inbox item ID matched a later drain record in one echo session.
They verified all 36 retained artifact hashes; the result did not establish durable or authoritative queue state, receiver comprehension or production safety.
At `d96b183`, both lenses passed the bounded restart observation: the same UUID resumed under a different PID, and the admitted notification remained visibly queued after the recorded wait.
They verified all 50 artifact hashes and found no drain in the captured transcript; this does not establish eventual delivery or general restart behavior.
Neither review independently attested the binary bytes at execution or performed a production operation.

At `1611097`, both lenses passed the V5 observation: after a separate manual input to the resumed session, the transcript records the prior accepted item's matching drain into that new input's run.
The echo response was to the manual input; it does not establish that the prior message was understood, and this is not evidence for an automatic wake policy.
They matched all 65 artifact hashes and recommended the wording correction in `611820f`.
