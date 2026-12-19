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

Check the outcomes that can change the verdict:

- the original outcome or later correction still fails;
- a caller, sibling path, retry, early return, login change, renamed top-level file or remote endpoint breaks;
- it works alone but fails when combined with the target branch;
- a check covers a different case, or another check already covers it;
- cost, secrets, external effects or decision authority cross an unstated boundary.

At design, compare the smaller reuse or simpler design. At shipment, name the observed result that rules out the wrong outcome and the unread or unrun scope. For an observed failure, the reviewer stays read-only and reports the smallest check the parent should run; reading alone is not a pass. Reuse [adversarial-evidence-review](references/adversarial-evidence-review.md) when reproduced and unproven evidence decide the verdict.

## Use a fresh provider

Use a context that did not author the work. Prefer another configured provider in non-interactive mode: Codex, Claude, OpenGateway Pi, OpenCode or agy. Record the provider, route and whether it started. Failure or unavailability is evidence, never a pass or silent fallback to the author's provider. Use two lenses only when two different risks matter; do not show one reviewer the other's result.

Return the exact subject, original source, provider/context, lens, verdict (`pass`, `block` or `defer`), completeness, unread scope, and findings with a concrete path or missing observation. A block names an outcome failure or new defect; a defer names the one needed observation.

The parent disposes every finding: **Act Before Ship**, **Bundle Anyway**, **Over-Worry** or **Valid but Defer**, with a reason and evidence. Write change-affecting findings into the owning contract. Keep the original verdict and re-review only a materially changed risk or repaired subject. If independent execution is unavailable, record it as unavailable; never substitute self-review or claim approval. Review evidence gives no authority and is not consumer acceptance.
