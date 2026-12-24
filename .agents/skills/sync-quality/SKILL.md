---
name: sync-quality
description: Compare an existing repository with current ac principles and propose a scoped maintenance plan. Use when the user names a repository to bring up to date, including follow-up reviews of a previous plan.
---

Use `$sync-quality OWNER/REPOSITORY` or a checkout path.
Resolve the named project and revision independently of the working directory.
Use the conversation and registered repositories to identify exactly one target.
If more than one still fits or none can be identified, ask for the repository before proposing an approval-ready plan.
Read the [company principles](<../../../docs/Core Operating Principles.md>), [decisions](../../../docs/Decisions.md) and [development guide](../../../docs/Development.md) from ac alongside the target's instructions, skills, history, build, CI and release conventions.
Record both revisions and the evidence used in the requesting conversation.
On repeat visits compare with the last reviewed revisions, approved items and observed results.
If that baseline is unavailable, say so and establish one.

Keep the target unchanged while planning.
For each concrete problem show the evidence, smallest useful change, benefit, cost, what it removes, a reason to keep the current approach and how to verify the outcome.
For every separately locked or configured part, show which everyday command runs type checks, lint, dependency boundaries and documentation links, and which files each one reads.
Count a check only when that command leads to it and it reported a result on this revision.
A settings file, an installed tool or a command that only a document names is not evidence.
Mark the rest missing, unavailable, excepted until a stated condition, or unknown.
Consider shorter instructions, awiki, nose, a move to Rust and Lean 4, TLA+ or a translator for [proofs replacing tests](<../../../docs/design/Proofs Replace Tests.md>) only where they solve a demonstrated problem.
Recommend no changes when appropriate.

Give the items stable names so the user can approve all or a subset.
Registration, interest in a tool and approval to plan grant no permission to edit.
Before execution match the approval to this repository, plan and current evidence.
Revisit affected items if the basis has changed.
Apply and verify only the approved work under the target's rules, preserving local edits.
Record what changed and what remains open for the next visit.
Keep publishing and deployment within their own authority.
