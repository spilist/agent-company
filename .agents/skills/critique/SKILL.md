---
name: critique
description: Ask a fresh independent reviewer one concrete question before a consequential change, then resolve what it finds.
---

Use review when a wrong result can reach a consumer. Ask at design and before shipment for a large change; use judgment proportional to the boundary.

## Ask first

Before seeing the author's rationale, derive the original outcome, the wrong result that could still pass, and the existing implementation to reuse. Ask:

> Is this the best result for the stated outcome? What concrete case would make it fail?

Then read the exact passable subject: for code, the combined base and head plus changed paths; for a proposal, its frozen digest. A branch-only diff or a hash without retrievable bytes is not enough.

## Find a concrete failure

Ask what the old path accepted, checked, followed and waited on, and whether the change still does. Then check that:

- the original outcome and later corrections hold;
- the change works combined with the target branch;
- each check covers the claimed case and repeats no other;
- cost, secrets, external effects and decision authority stay inside stated boundaries.

Block only when a person or company has met the trigger in real records, ordinary use reaches it, or the harm cannot be undone, such as lost data, a disclosure or an approval nobody gave. Record anything else as a known limitation, and ask for no repair or test of it.

At design, compare the smaller reuse or simpler design. At shipment, name the observed result that rules out the wrong outcome and the unread or unrun scope. For an observed failure, the reviewer stays read-only and reports the smallest check the parent should run; reading alone is not a pass. The parent runs stimuli in a claimed slot with a temporary `HOME`, never the reviewer. Reuse [adversarial-evidence-review](references/adversarial-evidence-review.md) when reproduced and unproven evidence decide the verdict.

## Use a fresh context

Use a context that did not author the work. Start it as a subagent or a fresh non-interactive run of the CLI you are running in, never another CLI: the commander switches those off in Settings. Record whether it started. Record `Fresh-Eye Satisfaction: parent-delegated` only after the independent result reached the parent and was read. Failure or unavailability is evidence, never a pass. Use two lenses with different risks, as the review record requires; do not show one reviewer the other's result. One reviewer is an exception only when a second cannot supply independent evidence, and the record says why.

Return the exact subject, original source, context, lens, verdict (`pass`, `block` or `defer`), completeness, unread scope, and findings with a concrete path or missing observation. A block names an outcome failure or new defect; a defer names the one needed observation.

The parent disposes every finding: **Act Before Ship**, **Bundle Anyway**, **Over-Worry** or **Valid but Defer**, with a reason and evidence. Write change-affecting findings into the owning contract. Keep the original verdict. For worker results, follow the [two-round limit](../member/SKILL.md#finish) and repeat review only after repairing a blocker. If independent execution is unavailable, record it as unavailable; never substitute self-review or claim approval. Review evidence gives no authority and is not consumer acceptance.
