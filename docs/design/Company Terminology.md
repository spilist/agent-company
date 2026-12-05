The company vocabulary deliberately adopts the operator's military metaphor while preserving authority, evidence and consumer outcomes as distinct concepts.
The owning [company decision](<../adr/Company and Conversations.md>) and [catalogue](<../Company Vocabulary.yaml>) carry the resulting choice.

## Inspected source

Read the local orchestration renderer `analyze/org_chart.py` at revision `19f6c3e8f840f2495e14bf57dd0046cc0cad9867` and its existing [December organization report](https://ceal-dev.corca.ai/internal/reports/org-202612.html).
The renderer's source SHA-256 was `2d020ab2984e5c762941dfa19e215d23137a604846a340dd42e26a995528bba6`.
The report distinguishes the human commander, AI operations officer, task forces, members and garrisons.
Its flow connects missions, tasks, sorties, reports, checkpoints, completion and deployment, alongside radio conversations, commander notes and an operations log.
No renderer was executed and no production service or inventory was changed.

## Adaptation

- Correct the earlier catalogue's designation of main as commander: main is the replaceable operations-officer assignment, while the human retains commander intent and reserved authority.
- Preserve the report's useful distinctions between a member, its garrison and an individual sortie; provider sessions are execution contexts rather than durable owners of work.
- Generalize the report's side-session task force into a temporary focused assignment that can work directly with the commander, without inventing another authority tier.
- Keep GitHub issues and PRs as linked records: a task need not be identical to an issue, and a report need not be a PR.
- Replace the report's merge-based completion count with consumer-confirmed completion for stated revisions, following the [core principles](<../Core Operating Principles.md>).
- Treat deployment as conditional on the task and preserve investigation and verification as useful contributions.
- Keep field exercises, inspection and after-action review as practices that can produce evidence and new tasks; their presence in the catalogue does not claim their runtime is implemented.

The [design comparison](https://github.com/spilist/agent-company/issues/14) selects one authored catalogue and a read-only Svelte projection over copying the old report or maintaining an independent diagram.
The [structure view](../../web/Structure.md) contains no private machine roster, invented activity counts or live operational claims.
