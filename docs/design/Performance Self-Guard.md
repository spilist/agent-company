---
profile: design
---

Performance is measured only when something feels slow, so there is no baseline and nothing that notices a slowdown.

## Existing practice

The legacy runtime measured performance every board write and gated it on a day-over-day rise.
`bin/perf_metrics.py:18` sets `REGRESSION = 1.5`, `rose` at line 85 fires when a day is more than 1.5 times the previous day, and `ratio_rule` at line 89 states the basis as the operator's 50 percent line.
`collect` at line 377 reads the GitHub call ledger, the gateway resource history, the suite CPU file and the native wait file, and appends one row to `state/perf-series.jsonl` per board write.
`bin/perf_ci.py` is the hourly GitHub consumer that fills the CI half, and `test_perf_metrics.py` crosses the writer to the verdict.
A crossed threshold showed in the board `perf` section with its source, and `bin/deploy-tails.py:136-154` filed a GitHub issue for a regression; that auto issue is not adopted here because outside publication still goes to the commander first.
Ceal splits CI scope, runs unit shards in parallel matrices and aggregates them under one `unit` check; Agent Company already adopts that in the [CI speed design](<CI Speed.md>) with the hosted before-and-after table from run 48588404226 (398 seconds) to run 48600751959 (225 seconds, runner minutes up 63 percent).

What Agent Company already has: worker statistics live from the journal in `web/src/Links.svelte` and `web/tests/company-stats.spec.ts`, the code-growth and CI-per-pull-request snapshot in `web/src/company-stats.json` regenerated with `node web/scripts/company-stats.mjs`, the browser suite in `make web-verify` that always runs end to end, and the installed-build capture in `ac workspace look` through `web/look.mjs`.
Those cover the end-picture S17 statistics (wasted sessions, token efficiency, CI wait and run time, code growth) by hand only: nothing times the felt speeds on the installed build, nothing keeps a trend, and nothing acts when a number worsens.
Token efficiency has no record anywhere: the journal keeps no per-sortie token record, so the company index shows `기록 없음` and this design keeps that honest absence instead of estimating one.

Measured on the installed build with a disposable copy of the production store (the same shape `ac workspace look` serves), a phone session at 390x844 touch read: board open (root load to the whiteboard region visible) 1096 ms, key input visible (one keystroke into the composer to value shown) 284 ms. The comment number from that session (626 ms) was read through the old `/api/comment` probe that has no route and returned 404, so it is invalid and must be re-measured; the probe now posts to `/api/commands` and measures state visibility honestly.
The state payload behind those numbers is 5.2 MB as delivered; a cold fetch took 623 ms, a repeat fetch 363 ms, and an If-None-Match fetch also returned 200 with the full body, so repeat board opens pay the full payload again.
Local `make verify` phases on this host, warm: `formal` 182.5 s serial on a fresh slot, `model-check` 51.3 s, `cargo test` 54.5 s, `docs-verify` 1.3 s, `structural` 2.3 s, `web-verify` 47.8 s with 102 Playwright tests passing in 34.6 s.
The nose blocking the verification failure is not the slowest thing: all of `structural` including nose took 2.3 s warm, while `formal` took 182.5 s.
GitHub runs for `spilist/agent-company`, last 24 hours against the previous 24 hours: run median from the collector's one bounded `gh run list` call (100-run window before the 24-hour filter, successful runs only), each number citing its run ids; queue median comes from the company-stats snapshot's per-run `queue_seconds` and is stored as `ci_queue_s` only when the snapshot date is within 2 days, else null. The hosted before-and-after table in CI Speed stays the reference for the before-and-after judgment.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| A new database table for performance history | Queries and bounds in the store, but a new record kind nobody else writes; the [goal conditions design](<Goal Conditions.md>) allows that only when a record is shown missing. | No other domain keeps a sibling series table; the store already carries request receipts. |
| Reuse readings and a bounded file | No new record kind: `observe` carries the current level, duty occurrences carry the alert, and a JSON series under evidence carries the trend the readings cannot. | `docs/design/Board Conditions.md` already routes levels to occurrences and posts; `web/src/company-stats.json` already carries a committed snapshot. |
| A manual spreadsheet | Numbers when somebody remembers, no trend, no alert. | The commander asked for a structure precisely because complaints were the only measurement. |

## Smaller alternative

Considered: print timings into `make verify` output alone.
Dropped because observation without a threshold creates no action when a number worsens; the legacy day-over-day gate is what turned a measurement into a board line.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| A felt speed above 1.5 times the previous 24-hour median is reported as needing attention, with the median and its source named, only when at least 2 previous samples exist and the median clears its floor | Handwritten | The measurements leave the process: HTTP timing, Playwright interaction, GitHub runs and file bytes are outside the model. | `web/tests/perf.spec.ts` runs `perf-trend --check` against a stand-in crossing series (exits 1) and a calm series (exits 0). |
| An occurrence begins when a level is first seen needing attention and posts once to its registered owner session; ownerless waits on the board, through unknown flaps and restarts | Lean | | |
| One sample per collection, the newest kept, and the series pruned to 30 days and 1000 rows | Handwritten | The series is a file the collector appends; ordering and pruning are file I/O. | A process test that appends beyond the bound and reads back the retained window. |
| The trend table on the company index, from history and snapshot records | Handwritten | Browser rendering and source-record linking are outside the model. | The browser suite reads each median with its date and source at 390 px. |

## Recommendation

Record lives in STORE/evidence/perf-series.jsonl (STORE/evidence under, outside the checkout, git-untracked). Metrics are floats on both sides so a `x.5` median never drops a row.
Collect the five felt speeds on the installed build through `web/look.mjs`, which already serves a disposable store copy with the installed binary on every `ac workspace look`; add a `perf.spec.ts` probe to the always-on browser suite that times the same three interactions against a fixture store.
The comment probe uses a per-probe nonce so a store copy that already contains `hello` cannot fake visibility, and posts to `/api/commands` as a `comment` command; it measures state visibility, not worker inbox delivery.
The hands-free writer is the host collect fragment in `web/scripts/perf-collect.json` (absolute series path, main installs it on a schedule; the worker cannot install) running `perf-trend.mjs` collect twice daily, plus `ac workspace look` as a second trigger of the same collector (`look.rs` passes the production series absolute path as `AC_PERF_SERIES`; the disposable copy gets the series read-only for display). CI uploads `target/perf-spec.json` as an artifact and the host collect step downloads it and passes `--spec-json`; `make verify` writes the wall it measured to `target/perf-verify.json` for the next fold (a wall older than a day is stale and written as null). Queue comes from the company-stats snapshot via `--queue-json` and only when its date is within 2 days, else null.
The fold keeps 30 days and at most 1000 rows, writes atomically, derives the previous-day medians, and exits 1 when a median is above 1.5 times its previous window and clears its floor (100 ms/ms/ms, 30 s verify, 10 s queue, 60 s run) with at least 2 previous samples, judging each metric on its own so one null does not hide the others; a latest sample older than 48 hours exits 2 (watch reports unknown, not ok, so a stopped collector never reads healthy). A `look` capture prints `perf regression: <metric> <ratio>x` on exit 1 instead of swallowing it as an infra skip, and reserves `perf fold skipped` for real infra errors.
A watch check reports the exit as needing attention and the duty occurrence posts once to its registered owner session; ownerless waits on the board. The watch fragment is `web/scripts/perf-checks.json` (check-only, under 10 seconds, no `gh`) and main installs it with absolute paths plus `web/scripts/perf-collect.json` twice daily; the duty run itself is built but not installed by this task. `look` keeps all 12 photographs for main's before-commander view (`rules.json` is the record); the output folder is caller-chosen and `look` does not auto-prune it.
Show the trend in the company index beside the S17 statistics it already carries, at phone width, with latest and previous-window medians citing their collection or run ids (`ci_ids` included); token efficiency stays `기록 없음` with no estimate, and a missing previous window shows `No prev window yet (2 needed, have N)` instead of failing open silently.
The series lives in STORE/evidence/perf-series.jsonl, outside the checkout and never tracked, so it cannot dirty the work tree or conflict between branches. The page reads it live at request time through Rust stats, never imports it at compile time. CI browser tests use a temp series via AC_PERF_SERIES so they never touch the production file; production `look` passes the production series absolute path.
Build the shared translator library once, then run the eight Lean proofs in parallel in `make formal`, because each spec build after that works only in its own directory: on a fresh slot this cut the cold wall from 182.5 s to 111.9 s (fully parallel without the shared-first step read 136.3 s and raced on the one shared build directory). The eight specs all `require` the one shared `crates/ac-cli/spec` library, so running them fully parallel races on its build directory; the shared build runs first and alone. The CI Lean cache now covers `crates/ac-cli/spec/.lake` as well as `src/**/spec/.lake`, so the saved minutes are not cold every run.
A regression the trend detects is notification through the occurrence; creating the journal work item from it stays with main, whose grant alone can open work, and auto filing a GitHub issue stays out because outside publication is a commander decision.
CI wall time is measured only: the remaining lever is hosted minutes, which costs money and is left to the commander.

## Acceptance

On the installed build the five felt speeds are measured hands free and recorded with their sources, and `make verify` passes.
The trend is readable at 390 px with every median citing its collection or run id.
A synthetic series crossing 1.5 times the previous median makes the watch check exit 1 and the occurrence posts once; a series below the line does not.
The `formal` before-and-after table above, from the same slot with cleared build directories, shows the cold wall falling; a failing spec still fails the target, and the hosted CI before-and-after table in CI Speed remains the reference for the pull request run.
