## Intent

Quote the commander's original words, the numbered requirements and the smallest result that meets them yet defeats those words.
Independent reviewers read this section first; keep secrets, private comments and machine names out.

Describe the concrete problem and resulting behavior; include a before/after example when useful.

## Basis

Link the issue or decision and explain any departure from its scope or assumptions.
Describe intent and why this change is needed; link existing rationale instead of repeating it.

## Decision and structure

State what this composes, extends or adds, and update the owning contract or primitive binding when behavior changes.
Link the design's Rule placement table and justify any handwritten decision, transition or selection, and its tests, that the table does not list.
For a consequential boundary, link independent critique for the reviewed revision and the disposition of its findings; explain when critique adds no independent evidence.
State relevant reversibility, persistent data or external effects, and the owner and completion condition of any cleanup.

## Validation

Give the evidence for the consumer outcome and any material limits; include recovery steps when the change needs them.
Bind checks and review to the candidate revision; distinguish unavailable observation from a passing result and technical acceptance from human acceptance.

## PR friction

What slowed this PR down, and how can someone reproduce it?
Leave the answer once on the private task as `ac:friction:<cause> <step and evidence>` (see `docs/Landing.md`).
Keep personal data, configuration, logs and internal text out of this PR.
