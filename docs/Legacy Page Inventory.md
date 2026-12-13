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

## Page and comment evidence

The adjacent analysis cache's `comments.sqlite` was opened with `mode=ro&immutable=1`. Count only `comment` rows with `author='operator'` and `deleted IS NULL`, grouped by stored path. An immutable view can omit uncheckpointed writes. These are historical page associations, not page loads, unique users, delivery receipts or evidence that a specific Svelte component ran. Counts are grouped by page family.

| Legacy page under the orchestration prefix | Rows | Rank |
|---|---:|---:|
| `index.html` | 228 | 17 |
| `sessions.html` | 214 | 17 |
| `dN.html`, 21 paths | 61 | 13 |
| `prompt.html` | 14 | 4 |
| `wake.html` | 7 | 8 |
| `decisions.html` | 6 | 13 |
| `structure.html` | 6 | 17 |
| Historical `first.html`, outside the current route table | 9 | 17 |

The 545 rows include 536 on paths in the inspected router. No qualifying rows were found for the promise, numbered goal or demo routes. P49 and P51 in `design/page-proofs.md` independently record direct requests for promise completion and demo navigation, dates, results and scenario tables. Retain the current partial promise and absent demo comparisons.

The report prefix has 130 rows on 25 paths. Fourteen rows span five retro pages. Daily pages have three on 2026-11-25, three on 11-28 and six on 12-02. The November monthly and fourth weekly reports have one each, IDs 974 and 1230. The December organization report has 18, IDs 961–1267. Team statistics have 11 on the November path and one on December 1, IDs 933–1021 and 920 respectively. `analyze/orch-web/src/lib/Structure.svelte:31–36` links organization, statistics and monthly, weekly and daily reports. The comments establish historical use of those destinations without attributing the navigation path.

### Report delivery callers and UI support

- Rank 7, **partial**. `analyze/server.py:102,106,110` delegates GET, HEAD and POST to the handler imported in `analyze/report_comments.py:28`. The latter uses `report_comment_delivery.py` for outbox and attachment handling at lines 93–94 and the event holder at 275, `report_comment_owed.py` for unanswered operator checks at 411 and 462 and `report_comment_display.py` for thread display at 599. `report_comments_http.py:157` serves `report_comments_web/client.js`, `paste.js` and the shared reference renderer. [Workspace](../web/Workspace.md) covers conversations, attachments and reply obligations. Historical report import and per-helper execution are unknown.
- Rank 17 unless noted. The router imports eleven views. All nineteen nested Svelte component caller lists match the [page inventory](<Legacy Page Inventory.md>). `routes/+layout.ts` disables server rendering and prerendering. `routes/+layout.svelte` wraps routed content. Under `src/lib/`, `read.svelte.ts` supplies live data to the eleven views and board, and the base path and timestamp type to the shell. `Board.svelte` imports `board.ts` and `timeline.ts` for layout and intervals. `Team.svelte` uses `team.ts` for member and wait facts. `Sessions.svelte`, `SessionLog.svelte` and `First.svelte` use `sessions.ts` for session rows and operator waiting time. `DecisionCard.svelte` and `Words.svelte` use `time.ts`. `board.ts` imports `reference.ts`. `Promises.svelte` uses `group.ts` to group by condition (rank 1). `Diagram.svelte` uses `diagram.ts` for route diagrams (rank 8). `board.css` styles Board and Structure, `sessions.css` styles Sessions. Preserve the corresponding parent comparisons and unknown individual use. `fixture.ts` and `board-feed.golden.json` have test callers only in this source search.
- Rank 6. For the current push boundary cite `.githooks/pre-push`, `docs/Development.md` and `cargo xtask verify`. The outgoing history check and full verification are separate. Legacy hook installation remains unknown.
