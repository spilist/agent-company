The operations journal view renders the same observed missions, tasks, ownership, reports and assessments that agents read through `ac journal show`.
The [journal contract](<../crates/ac-cli/src/journal/Journal Contract.md>) owns its semantics, authority and persistence boundary.

## Build and read

```sh
make journal-view STORE=/path/to/persistent-store
make journal-view STORE=/path/to/persistent-store TASK=task-id
```

Open `web/dist/journal.html` directly in a browser.
The standalone Svelte rendering needs no network or client JavaScript and identifies its observation time and source store.
Regenerate it after changes; it is a snapshot rather than a live subscription.
The generated JSON and HTML are local disposable outputs and can contain private conversation content.

The view orders tasks requiring assessment and tasks with waiting conditions first, then shows active, ready and historical outcomes.
Current acceptance appears only for the current task state; older requirements and assessments remain available in each task's history.
Mission details separate adopted intent from the original request, neighboring source messages and snapshot identity.
Evidence references remain text, so untrusted schemes cannot execute through links.
The audit section exposes committed commands and receipts without replacing the simpler current-work view.

[Journal.svelte](src/Journal.svelte) renders the [CLI projection shape](src/journal.ts).
The [browser qualification](tests/journal.spec.ts) creates actual records through the CLI and exercises acceptance, revised requirements, waiting, source preservation and escaped text at mobile and desktop sizes.
Both this page and the [structure view](Structure.md) share the standalone Svelte renderer.

The [live workspace](Workspace.md) adds browser intake, session assignment, comments and consumer assessments over the same journal transitions.
