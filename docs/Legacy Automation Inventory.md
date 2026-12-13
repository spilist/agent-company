This read-only inventory compares the automation in `~/.cache/ceal-orchestration` with ac. All legacy paths are relative to that tree. No legacy program was executed. [Operating Coverage](<Operating Coverage.md>) tracks qualification.

Rank names the [responsibility to investigate](<Legacy Priorities.md>). Within a rank, check E2 first (a commander action or reported impact on that device), then E1 (an observed operation, failure or replay), then E0 (only a source, configuration or related record). E0 leaves value and use unknown. A start, stop or installation proves only that management action. It cannot establish a successful scheduled run. Unless otherwise named, numbered observations below refer to lines of `state/check.log` in the retained snapshot. Event references give `state/events.db` table `events`, keyed by `at` and `kind`. Historical observations can predate this source.

For ac, paths starting in `workspace/` are under `crates/ac-cli/src/`. **Partial** identifies a related capability, **absent** a gap in the named source search. Neither authorizes retiring a writer.

## Timers and service entry points

The 32 files under `systemd/` declare 10 timers, two paths and 20 services. Each trigger below targets the same stem with `.service`. Each named service supplies its command in `ExecStart`. The service manager is the immediate caller. `bin/install-units.sh:5–14,18–32` links the three experiment pairs separately or all definitions in the normal path. The normal user install requests immediate activation for agent upgrade, repack, remote sync and measures only.

| Unit stem and trigger | Legacy operation | ac comparison | Rank | Evidence by device |
|---|---|---|---|---|
| `ceal-orch-tick.timer` every 15 min | Lock, run snapshot of `bin/admin-chan-check.sh` | Partial, `workspace/schedule/mod.rs` and `workspace/delivery/Delivery Contract.md` track periodic work and delivery. Duty checklist differs. | 1 | Timer E1, 126261 connects a pause with seven waiting reviews and records resumption. Service E1, event 1794576177 opened records a finished tick in the unit journal. Its exit result is truncated. |
| `ceal-orch-fastgate.timer` every two minutes | Same lock, snapshot of `bin/pr-review.py gate` | Partial, [Landing](Landing.md) checks queued integrations. | 6 | Timer E1, 217677 lists the running fast gate. Service E0, 36116 distinguishes the event that started a review. |
| `ceal-fresh-eye.timer` at :08, :23, :38, :53 | `bin/fresh-eye-review.sh` consults `bin/adapt_cycle.py` | Partial, `.agents/skills/critique/SKILL.md` provides independent review without this adaptive timer. | 10 | Timer E1, installed at 5373 and disabled at 182169. Service E0, overdue review at 218980 gives no launch receipt. |
| `ceal-d663-goal-pick.timer` every 15 min | `bin/goal_pick.py` selects work | Partial, `workspace/worker/Worker Contract.md` covers automatic local pickup, not this focus experiment. | 3 | Timer E2, operator-directed stop at 217675–217676 after active status at 192398. Service E0. |
| `ceal-d663-goal-watch.timer` every two minutes | `bin/goal_watch.py` checks progress | Partial, [Board Conditions](<design/Board Conditions.md>) tracks standing. | 3 | Timer E2, 192398 and 217675–217676. Service E0. |
| `ceal-d663-thread-watch.timer` every two minutes | `bin/thread_watch.py` checks threads | Partial, `workspace/owed.rs` tracks replies. | 5 | Timer E2, operator-directed stop at 217675–217676. Service E0. |
| `ceal-goal-measures.timer` hourly | `bin/goal_measures.py` collects measures | Partial, [Board Conditions](<design/Board Conditions.md>) and `workspace/stats.rs` track a different set. | 15 | Timer E1 for installation only, service E1 for manual start and reported measurements at 181503. |
| `ceal-agent-upgrade.timer` daily 04:23 KST | Update providers and record failed probes | Absent in `workspace/worker/`. | 18 | Both E0 for execution by these units. 140033 records the operator exchange on upgrade scope. The prior inventory records successful upgrades on November 11 without identifying the caller. |
| `ceal-orch-repo-repack.timer` every 15 min | Product checkout Git maintenance | Absent in `workspace/schedule/`. | 18 | Timer E1 for installation at 162264. Service E0. 161982 records the earlier manual cleanup. |
| `ceal-ro-snapshot.timer` every five minutes | Refresh read-only journals and less frequent trees. `bin/deploy-now.sh:148` also schedules a service start after deployment. | Partial, [Operating Coverage](<Operating Coverage.md>) covers store backup, not seat distribution. | 16 | Timer E0 for the periodic path. Service E1, 83829 and 83874 report failure and recovery. 11136 records a distinct post-deploy firing and test contamination. |
| `ceal-orch-remote-sync.path` | Main-ref change calls `bin/remote_sync.py`. Tick also calls it at line 67. | Absent in `workspace/landing/` for remote checkout mirroring. | 16 | Path E1, loaded and active at 176190. Service E0, a remote revision alone cannot identify the caller. |
| `ceal-seat-policy.path` | Local or remote tier file changes call `bin/seat-policy-publish.py` | Partial, `workspace/credentials.rs` handles grants, not policy distribution. | 16 | Both E0. |
| `ceal-analyze-static.service` | `default.target` starts `analyze/server.py` | Partial, [Workspace](../web/Workspace.md) serves the current UI. | 7 | E1, active after restart at 109718. Live readback remained pending. |
| `ceal-room.service` | `bin/room-transport.py` relays messages. 217677 names a timer outside these definitions. | Partial, `workspace/delivery/Delivery Contract.md` handles addressed delivery. | 5 | E1, relay failure and recovery at 5734 and 5739. |
| Local seat service and instance template (`ceal-seat-*.service`) | `default.target` starts snapshot of `seats/run.sh` | Partial, `workspace/worker/Worker Contract.md` distinguishes local starts and remote observations. | 3 | Both E2 for the operator-directed stop of the base and instances 2–5 at 217675–217676. No work result follows from a stop. |
| `ceal-follow-main.service` | External timer recorded at 5373 calls deployment through `bin/follow-main.sh` | Partial, [Landing](Landing.md) deploys ac itself. | 12 | E1, 23398 records dispatched CI and 34833 a startup failure. |
| `ceal-logrotate.service` | `default.target` starts product `scripts/agent-runtime/run-logrotate.sh` | Absent in `workspace/schedule/`. | 18 | E0. |
| `ceal-tmp-reap.service` | Host temporary-file cleanup, trigger unknown | Partial, `workspace/worker/Worker Contract.md` covers slot cleanup. | 11 | E0, 19608 describes added roots. |
| `ceal-worktree-reap.service` | Host worktree cleanup, trigger unknown | Partial, same slot contract. | 11 | E1, 31259 and 33726 report failed unit state. Successful cleanup unknown. |

### Other periodic callers

`bin/admin-chan-check.sh` is also a dispatcher. Lines 13–18 start PR review, digest vanished units and inspect review freshness. Lines 40–52 forward wake changes and dispatch results. Lines 56–67 call the link guard, feedback triage, live failure digest, SLO collection, prompt and radiator refresh, decision release, board production, carrier alerts and remote sync. Lines 68–85 advance the operator-answer cursor. Lines 86–89 run trash retention, monthly log rolling, job cleanup and a landing-wait sweep. See the [bin inventory](<Legacy Bin Inventory.md>) for the individual scripts. An observed tick does not prove each conditional branch.

Session jobs are a separate source of periodic work. `bin/prompt_snapshot.py:86–88` reads both session routine and scheduled task inputs. The retained December 11 `state/prompt-snapshot.json` has an unreadable routine source and an empty scheduled task list. It cannot reconstruct every historical job or establish the host crontab.

| Recorded main-session job | ac comparison | Rank | Historical observation |
|---|---|---|---|
| Daily retrospective and goal window | Partial, `workspace/retro.rs` and `web/src/Retro.svelte` schedule and display summaries. | 2 | E2, first run at 30090 and renewal with an operator correction at 67373–67374. The earlier 09:03 schedule at 25294 later changed to 08:33. |
| CI failure classification sweep | Partial, [Landing](Landing.md) checks CI on integrations. | 6 | E1, started at 29010, renewed at 54616 and recorded retired at 67375. |
| Premortem | Partial, [Board Conditions](<design/Board Conditions.md>) records standing. | 3 | E1, 65138 records a run. 143297 records recreation every three hours. |
| Schedule renewal reminder | Absent in `workspace/schedule/` for expiring session jobs. | 8 | E0 for execution of the reminder. 54616 and 67375 document scheduling. |

## Hooks and mod

`bin/main_codex_config.py:22–31,49–53` builds the compact hooks and MCP command. `bin/install-hooks.sh` links the Claude files. `design/block-ways.md:3–16` describes registration and retired guards. The five command guards below run on PreToolUse. Counts are records grouped by `kind` in the retained `friction.jsonl` on December 13, 2026. They measure intervention, with no attribution to the current revision or proven benefit. The [page inventory](<Legacy Page Inventory.md>) covers the Git push hook.

| Legacy source | Function and caller | ac comparison | Rank | Evidence |
|---|---|---|---|---|
| `pre-compact-hook.sh` | PreCompact writes a bounded pointer file | Partial, [Context Recovery Qualification](<design/Context Recovery Qualification.md>). | 4 | E1, 25294 reports a live 853-byte snapshot with two incorrect lines. Thirty retained `snapshots/precompact-*.md` files have the generated header. |
| `after-compact-hook.sh` | SessionStart compact prints the latest pointers | Partial, `crates/ac-cli/src/conversations/context_hook.rs`. | 4 | E1, 25294 records running both hooks live. Recovery correctness remained open. |
| `claude-hooks/guard-discard-worktree.mjs` | Protects destructive commands and worktrees | Partial, [Development](Development.md) covers checkout discipline. | 14 | E1, 1,865 irreversible and 257 discard records. Line 114 maps both kinds. |
| `claude-hooks/guard-process-listing.mjs` | Guards process information. Also imported by discard and history at line 3 of each. | Absent among `.codex/hooks.json` guards. | 14 | E1, 422 records. |
| `claude-hooks/guard-empty-path.mjs` | Checks substituted directory paths | Absent among the same guards. | 14 | E1, 133 records. |
| `claude-hooks/guard-primary-history.mjs` | Protects primary history | Partial, [Development](Development.md) requires separate branches. | 14 | E1, five records. See `design/hook-block-sweep-20261201.md:65`. |
| `claude-hooks/guard-future-stamp.mjs` | Checks future timestamps | Absent among `.codex/hooks.json` guards. | 14 | E1, 33 records. |
| `claude-hooks/guard-ask-via-decide.mjs` | Stop invokes the shared prose detector at lines 18 and 44 | Partial, `workspace/Workspace Contract.md` provides explicit decisions. A decision record and an agent judgment serve different roles from language matching. | 13 | E1, 153863 records registration and an isolated block and pass check. Ordinary production use unknown. |
| `claude-hooks/command-shape.mjs` | Five command guards call its runner. Stop imports the entry check. | Absent for shared shell-shape inspection in `.codex/hooks.json`. | 14 | E0 for this helper. Guard counts cannot identify the parser in use. |
| `claude-hooks/friction-log.mjs` | `command-shape.mjs:3,37` records blocks | Partial, `workspace/Workspace Contract.md` records operation receipts. | 14 | E1 for the block log, exact writer revision unknown. |
| Retired guard kinds `guard-verdict-channel`, `guard-empty-parallel-window`, `guard-subagent-tier`, `guard-detached-watcher` | Historical verdict, parallel-window, tier and watcher checks. Precise callers unavailable. | Absent as guards in `.codex/hooks.json`. | 14 | Each E1, respectively 227, 61, 16 and one record. Retirement at `design/block-ways.md:15`. |

Mod paths below are relative to `mods/ceal-orch/`. The marketplace entry `../.claude-plugin/marketplace.json:5` locates the plugin. `.claude-plugin/plugin.json` declares it. Both are configuration, E0 for a particular load. ac routes through its workspace and [worker adapters](<../crates/ac-cli/src/workspace/worker/Worker Contract.md>), with no corresponding marketplace loader established.

| Legacy source | Function and caller | ac comparison | Rank | Evidence |
|---|---|---|---|---|
| `hooks/hooks.json` | Claude plugin loader selects `register.tsx` at line 1 | Partial, `.codex/hooks.json` registers session events. | 13 | E0, other paths also load the module. |
| `hooks/register.tsx` | Claude subscribes to prompt, turn, stop, session, tool, command and render events at lines 606–717. The watch loop probes and starts `bin/main-watch.sh` at 499–508. | Partial, `workspace/delivery/hook.rs` and `web/src/Decisions.svelte`. | 13 | E1, lines 503, 561–564 and 626 match `state/mod-watch.txt` (script found), 115 `state/mod-instances.log` entries and 300 `state/orch-tool-heal.log` listing records. These do not prove wake delivery. |
| `hooks/orch-tool.ts` | `register.tsx:554–555,574–577,693` registers and runs list, post, respond and decide | Partial, `workspace/Workspace Contract.md` owns authenticated operations. | 13 | E1 for an orch tool disconnection at 2225, E0 for any particular action in this file. |
| `hooks/ask-rules.ts` | `register.tsx:8` and `orch-tool.ts:3` use review, response and decision rules | Partial, `workspace/Workspace Contract.md` binds questions to current premises. | 13 | E0, 140244 describes the path refusal change only. |
| `hooks/decision-answer.ts` | `register.tsx:1,704` parses command answers and exports closure | Partial, `workspace/Workspace Contract.md` covers answer binding. | 13 | E0. `state/decision-relay.log` records relay events, a different operation. |
| `hooks/list-rules.ts` | `register.tsx:12` reads owed comments and `orch-tool.ts:5,94` formats the list | Partial, `workspace/owed.rs`. | 5 | E0. |
| `mcp-action.ts` | `bin/main_mcp.py:14,60–65` invokes the Bun action adapter, including page actions at lines 41–48 | Partial, `workspace/Workspace Contract.md` owns the CLI operations. | 13 | E0 for production. 179440 and 183313 describe a stalled test child. |
| `mcp-bundle.ts` | `mcp-action.ts:12` calls the builder only without a supplied bundle. Builder line 6 selects `hooks/register.tsx`. | Absent for this Bun host in `workspace/worker/`. | 13 | E0. The child may have used a prebuilt bundle. |

## Analyze server modules

The first 27 rows cover every top-level Python module in `analyze/`. Caller names without an extension denote Python files there. References are static entry points or imports. E0 means a module-specific operation could not be established. A page view or a database row alone cannot distinguish the server, a helper and a direct writer. The [page inventory](<Legacy Page Inventory.md>) covers the separate Svelte components.

| Legacy source | Function and caller | ac comparison | Rank | Evidence |
|---|---|---|---|---|
| `server.py` | HTTP entry from `systemd/ceal-analyze-static.service`. Line 118 starts background refresh. | Partial, `web/Workspace.md` serves a different application. | 7 | E0 for production attribution. Event 1795623820 landed describes test launches only. 109718 confirms the unit restart. |
| `google_login.py` | Sign-in and route checks in `server:80` and `report_comments:180` | Partial, `workspace/credentials.rs` uses session credentials. | 17 | E0. Product login records do not identify this server. |
| `report_comments.py` | `server:36,102–110` uses the journal and HTTP handler. `bin/thread_watch.py:12` also imports it. Lines 586–593 refresh the radiator using the 180-second TTL in `bin/radiator_source.py:28`. | Partial, `workspace/Workspace Contract.md` covers conversations and replies. | 7 | E2, 182453 ties a commander complaint about closing an unanswered reply to the earlier implementation. 187321 records a refusal. |
| `report_comments_http.py` | `report_comments:28–32` exports request and journal handlers | Partial, `workspace/Workspace Contract.md` owns requests and receipts. | 7 | E0. |
| `report_comment_delivery.py` | `report_comments:93–94,275` creates the outbox and binds deliveries | Partial, `workspace/delivery/Delivery Contract.md`. | 5 | E0. |
| `report_comment_display.py` | `report_comments:599` formats a thread | Partial, `web/Workspace.md` displays conversations. | 7 | E0. |
| `report_comment_owed.py` | `report_comments:411,462` checks unanswered operator messages | Partial, `workspace/owed.rs`. | 5 | E0 for this extracted helper. 182453 records the earlier failure. |
| `comment_images.py` | Comment, delivery, display and preview imports. `bin/main_events.py:225–226` validates and reads attachment manifests. | Partial, `web/src/MessageImage.svelte` and `workspace/delivery/`. | 7 | E0. |
| `orch_pages.py` | Decisions, reports and retrieval from `report_comments:497–499`, `orch_sessions:149` and `orch_web:73` | Partial, `web/src/Decisions.svelte` and `web/src/Retro.svelte`. | 2 | E0. |
| `orch_web.py` | App dispatch and data from `report_comments:22`, `orch_board:377`, `orch_pages:16` | Partial, `web/Workspace.md` and `workspace/board/`. | 1 | E0. |
| `orch_board.py` | Board data from `orch_web:52`, `orch_header:25`, `orch_pages:75`, `orch_sessions:14`, `org_chart:15` and `report_comments_http:13` | Partial, `workspace/board/`. | 3 | E0, 183970–183971 report a failed import. |
| `orch_board_feed.py` | `orch_web:426–428` selects near or old sessions on changed feeds | Partial, `workspace/board/` exposes a different projection. | 17 | E0. |
| `orch_goals.py` | Goal movement for `orch_board:13`, `orch_pages:15`, `orch_web:72` | Partial, [Board Conditions](<design/Board Conditions.md>). | 3 | E0. |
| `issue_state.py` | Issue and seat state for `orch_board:283`, `orch_goals:8` | Partial, `workspace/worker/` covers worker state. | 3 | E0. |
| `orch_header.py` | Identifiers and freshness labels from `orch_web:10` | Partial, `web/Workspace.md` supplies conversation metadata. | 17 | E0. |
| `orch_sessions.py` | Session summaries for `orch_board:340`, `orch_web:53` | Partial, `web/Workspace.md` covers sessions. | 17 | E0. |
| `session_stored_rows.py` | Stored answers, messages and room history from `orch_sessions:18` | Partial, `crates/ac-cli/src/conversations/Conversation Contract.md`. | 17 | E0. |
| `orch_team.py` | Rules and stop groups for `orch_board:16` | Partial, `web/src/Company.svelte` and `workspace/stats.rs`. | 3 | E0. |
| `orch_wake.py` | Wake and prompt data for `orch_wakelist:7` and `orch_web:272` | Partial, `workspace/delivery/Delivery Contract.md`. | 8 | E0. |
| `orch_wakelist.py` | Windowed wake statistics for `orch_board:14` and `orch_sessions:15` | Absent in `workspace/stats.rs`. | 8 | E0. |
| `orch_preview.py` | Preview routes for `report_comments_http:14`, landing checks in `bin/landing_merge.py:101–112` and watch results in `bin/main_watch_events.py:236` | Partial, `workspace/landing/screens.rs` compares captures. | 7 | E1, 178034 records a held mock waiting circularly on approval. No successful preview established. |
| `blocked_mock.py` | Blocked work for `orch_web:287` and settlement proposals in `bin/blocked_settle_proposals.py:50` | Absent in `workspace/landing/` for settlement proposals. | 7 | E0. |
| `ask_via_decide.py` | Prose detector from `claude-hooks/guard-ask-via-decide.mjs:18,44` and `report_comments:209,279` | Partial, `workspace/Workspace Contract.md` records explicit questions and reviewed answers. Preserve agent judgment. | 13 | E0 for this exact detector. 153863 reports a Stop replay without naming its helper revision. |
| `month_retro.py` | CLI entry at lines 76–77 renders the month. Main ran it manually. | Partial, `workspace/retro.rs` schedules summaries. No monthly renderer established. | 17 | E2, event 1796089800 closed records regenerated weekly links. Event 1796090041.214 told connects the same run to a commander-visible chart regression. |
| `org_chart.py` | Organization diagrams from `orch_web:309`, `month_retro:9` and `bin/retro/run.sh:24` | Partial, `web/src/Company.svelte`. | 17 | E2, event 1796090041.214 told records the monthly renderer overwriting the chart and the commander noticing the regression. 153314 records an earlier import failure. |
| `team_stats.py` | Monthly statistics for `month_retro:43` and `org_chart:18,318–322`. Reads `team_stats_november.json` at lines 25 and 424. | Partial, `workspace/stats.rs` tracks sorties and time to the next worker. | 15 | E2 for the generator, event 1796079000.565 told ties a commander report of a missing day to the CI parser. E0 for the notes dataset. |
| `team_stats_brush.py` | Statistics range filter from `team_stats:14` | Absent in `workspace/stats.rs` for this interaction. | 15 | E0, 153314 mentions a test profile collision. |
| `report_comments_web/client.js` | `report_comments:44–46` loads the annotation client served by `report_comments_http:157`. Lines 3 and 688 poll every 30 seconds. | Partial, `web/Workspace.md` covers conversations and refresh. | 7 | E0, 109718 distinguishes headless checks and live use. |
| `report_comments_web/paste.js` | `report_comments:44–46` loads the image helper before the client. `client.js:205,237–238,340` attaches images, keeps drafts and holds refresh. | Partial, `web/src/Composer.svelte` handles attachments. | 7 | E0. |

## Remaining scope

A literal filename search of `events.subject` and `events.ref` used SQLite in read-only immutable mode. Uncheckpointed writes may be missing. The search covered the listed source directories and their direct references in `bin/`, the retained check log, friction records, snapshots, mod state, `design/block-ways.md`, and the [legacy database observations](<Legacy Database Evidence.md>). It excludes running the old system, loading its plugin, reading external host crontabs and asserting that an installed user manager matches the checkout. E0 entries remain open for evidence tied to a specific device. For a retained trace, check the caller and outcome separately before transferring credit. The [operations inventory](<Legacy Operations Inventory.md>) covers the seat, room, promise and report owners.
