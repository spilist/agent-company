This read-only inventory covers the legacy analysis UI source under `~/.cache/ceal-orchestration/analyze/orch-web/src`, the repository push hook and source-configured cron references. No legacy program was executed. A Svelte import or route establishes a possible caller, not that a person loaded it. `web/Workspace.md` is the related ac user surface throughout; partial comparisons do not assert equivalent detail. The ranks refer to [the overall responsibility ordering](<Legacy Priorities.md>), not independent proof of each component's value. Historical use not specifically cited is unknown.

## Page routes

`routes/[...path]/+page.svelte` selects these views; `routes/+layout.svelte` wraps the route. The legacy server routes and data are owned by `analyze/orch_web.py` and `analyze/orch_pages.py` as detailed in the [automation inventory](<Legacy Automation Inventory.md>).

| Legacy page component and route | Purpose and caller | ac comparison and historical evidence |
|---|---|---|
| `First.svelte`: `/`, `index.html` | Main board, selected by route | Partial: workspace boards and decisions, `web/Workspace.md`; `state/check.log:216123` records board screenshot review, not use of every child. Rank 17. |
| `Promises.svelte`: `promises.html` | Promise list, selected by route | Partial: workspace promise panel and outcomes, `web/Workspace.md#promises-and-outcomes`; `design/page-proofs.md` P49 records operator requests c733 and c876 for completion and IDs. Rank 1. |
| `Sessions.svelte`: `sessions.html` | Session history and communication, selected by route | Partial: workspace session and live terminal; individual route use unknown. Rank 17. |
| `Words.svelte`: `decisions.html` | Decisions listing, selected by route | Partial: workspace decision list; `state/check.log:216649` records answered decisions, not use of this page. Rank 13. |
| `Structure.svelte`: `structure.html` | Reports, operation structure and metrics, selected by route | Partial: workspace boards; `design/page-proofs.md` P14 records a request for one-click retrospective access. Rank 17. |
| `Routes.svelte`: `wake.html` | Displays wake routes; selected by route | Partial: delivery status `crates/ac-cli/src/workspace/delivery/Delivery Contract.md`; route use unknown. Rank 8. |
| `Prompt.svelte`: `prompt.html` | Prompt and carrier context; selected by route | Partial: bounded context recovery `docs/design/Context Recovery Qualification.md`; route use unknown. Rank 4. |
| `Decision.svelte`: `dN.html` | Individual decision; selected by route | Partial: workspace decision conversation; route use unknown. Rank 13. |
| `Goal.svelte`: `goal-N.html` | Individual goal; selected by route | Partial: journal/workspace goals; `state/check.log:115542` records operator words motivating goal-page improvements, not every goal view. Rank 17. |
| `Demos.svelte`: `demo/`, `demo/index.html`; `Demo.svelte`: `demo/<name>.html` | Demo listing and named demo; selected by route | Absent: no comparable product demo route established; individual route use unknown. Rank 17. |

## UI components

All paths in this table are relative to `analyze/orch-web/src/lib/`. Each component is called by the listed source import; visual composition is not proof of execution. For components without a specific historical trace, neither invocation nor commander value was established in the inspected `design/page-proofs.md` and `state/check.log` references. Rank 17 is the general page-surface investigation tier, unless a more specific responsibility is named.

| Component | Purpose and source caller | ac comparison and evidence |
|---|---|---|
| `Board.svelte` | Board and team display; imported by `First.svelte` | Partial: workspace board; board screenshot review `state/check.log:216123`. Rank 17. |
| `Carrier.svelte` | Carrier state; `Team.svelte` | Partial: current session and main routing; individual use unknown. Rank 4. |
| `DecisionCard.svelte` | Decision card; `Decision.svelte`, `First.svelte` | Partial: workspace decisions; individual use unknown. Rank 13. |
| `Diagram.svelte` | Route diagram; `Routes.svelte`, `Prompt.svelte` | Absent: no equivalent operational diagram established; individual use unknown. Rank 17. |
| `Info.svelte` | Information popover; `Team.svelte`, `Board.svelte`, `ui/Shell.svelte` | Partial: workspace details; use unknown. Rank 17. |
| `PromiseDone.svelte` | Promise completion control; `Board.svelte`, `Promises.svelte` | Partial: workspace promise outcome, `web/Workspace.md`; operator request P49 above concerns the surface and does not establish that this component ran. Rank 1. |
| `PromiseState.svelte` | Promise state; `Board.svelte` | Partial: workspace promise state; use unknown. Rank 1. |
| `RedAfter.svelte` | Time-sensitive status styling; `Team.svelte` | Partial: workspace status display; use unknown. Rank 17. |
| `Ref.svelte` | Render a reference; `Rich.svelte` | Partial: workspace source references and links; use unknown. Rank 17. |
| `Rich.svelte` | Render rich text and references; `Board.svelte`, `Wake.svelte`, `Goal.svelte`, `Promises.svelte`, `First.svelte`, `Sessions.svelte` | Partial: workspace text and attachments; exact formatting parity and use unknown. Rank 17. |
| `SessionLog.svelte` | Session log view; `Sessions.svelte` | Partial: workspace session terminal and stored conversations; log parity and use unknown. Rank 17. |
| `Tag.svelte` | Board tag; `Board.svelte` | Partial: workspace status labels; use unknown. Rank 17. |
| `Team.svelte` | Team and carrier state; `Board.svelte` | Partial: workspace company panel; use unknown. Rank 17. |
| `WaitList.svelte` | Waiting entries; `Board.svelte` | Partial: journal waits and workspace board; use unknown. Rank 17. |
| `Wake.svelte` | Wake activity; `Structure.svelte` | Partial: workspace delivery state; use unknown. Rank 8. |
| `ui/Composer.svelte` | Session message composition; `Sessions.svelte` | Partial: workspace composer; exact session delivery parity and use unknown. Rank 5. |
| `ui/Modal.svelte` | Modal control; `Info.svelte`, `Words.svelte` | Partial: workspace UI dialogs; use unknown. Rank 17. |
| `ui/Shell.svelte` | Shared page header/navigation; all routed views except imported children | Partial: workspace page shell; use unknown. Rank 17. |
| `ui/Tabs.svelte` | Session tabs; `Sessions.svelte` | Partial: workspace terminal/session navigation; use unknown. Rank 17. |

## Push hook and cron configuration

| Device | Caller and behavior | ac comparison and historical evidence |
|---|---|---|
| `.githooks/pre-push` | Git's pre-push hook when manually linked as described in the file; only allows HEAD, runs `bin/check-script.sh --suite-once`, and refuses a push if HEAD moves during the gate. `design/tool-drift.md:154` names `bin/remote_sync.py` as the sync owner. | Partial: `.githooks/pre-commit` and `make verify` gate ac development, but do not establish identical push-time protection. `design/tool-drift.md:154` records operator decision d643 A for the private remote without CI, and a scratch remote test; the currently installed hook and its actual invocations remain unknown. Rank 6. |
| Cron definitions | No `crontab`, `/etc/cron`, `cron.d` or `cron job` reference was found by text search in legacy `systemd/`, `design/`, and `bin/` excluding test files. The declared periodic timers are inventoried in [Legacy Automation Inventory](<Legacy Automation Inventory.md>). | Partial: ac delivery and standing conditions exist; scheduled duties are not established. On 2026-12-10 a read-only `crontab -l` returned `no crontab for hwidong`; other users, system cron and past installations were not inspected. A source search does not establish that no external cron task ran. Rank 8. |
