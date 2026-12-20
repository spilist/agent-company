---
profile: design
---

The workspace's whole snapshot grows with every comment, wiki publication and journal entry, and on 2026-12-19 it passed the client's read bound for the second time in six days.
Worker resume, worker start, `worker pass` and `ac workspace show` read it, so each stopped with "Workspace response exceeds the 64 MiB limit for this read", and waiting work did not resume until the bound was raised by hand.
The commander asked for the cause to be fixed with the [design meta-patterns](<../Design Meta-Patterns.md>), not for another number.
Consumers need the services that keep work moving to read only the state their transitions use, a board that shows a growing snapshot or a repeatedly failing loop before work stops silently, and a way to read on when the whole snapshot is over its bound.
The proof obligation is that each narrowed read gives its callers the same answers as the whole snapshot on every field they read, and that a dropped field, a stuck row or a silent stop each has a test that fails.

## Existing practice

The service already has three narrow reads.
`state?task=` narrows by task, `state?seat=true` and `store/seat_view.rs` build the seat selection from SQL without comments, wiki or history, and the landing queue reads `landing/evidence.rs::decision_view` in process.
The board's `look`, `board`, `first` and `stats` views cut what a page draws, but each first builds the whole typed snapshot on the server.
`worker/machines/peer.rs` already finds its worker-limit notices by SQL.
`upgrade::pending` already shows a condition from a file beside the journal.
This design reuses all of them: one new SQL-built view in the shape of `seat_view`, the SQL notice read, and the file-backed condition.
It adds no protocol: the view is a query on the existing route and the omit option is a query too.
`seat_view` itself cannot serve supervision.
It slims each task to the actor of its reports and each thread to its expected basis for the pickup, and it carries no grants, sessions' standing conditions or `own_report_sequence`, while supervision compares whole task rows, a thread's whole `basis` and grants by name.
Extending it would change the shapes the pickup reads, so the two views share their building blocks (`threads`, `conversation::questions`, `read_journal`) and keep their own rows.

Measured on the installed service on 2026-12-19 at about 10:25 KST: the whole snapshot is 69.4 MB encoded (81 MB pretty), of which comments are 20.2 MB, the published wiki 18.9 MB (its proposal reviews 13 MB), the journal 13.7 MB and delivery, threads, questions, goals and grants about 4 MB together.
The `look` view is 11 MB.
The whole snapshot took 4.6 s to read and parse in `show`.
Its pretty size was 74.7 MB at 06:21 and 81.3 MB at 10:25, about 1.6 MB an hour, which is about 32 MiB a day encoded; that is two points, a rough pace and not a trend.
At that pace the half-bound warning (128 MiB) comes in about two days and the 256 MiB bound in about six, which is how the 64 MiB bound raised on 2026-12-13 lasted six days.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| Proposal: a SQL-built `workers` view for supervision, the board rows for growth and failing loops, `show --omit` | Supervisors stop depending on the record count and the server builds nothing for them. Human readers keep the same whole snapshot, bounded, with a way out. | `command_test/worker_view.rs` compares every field with the snapshot and shows the view survives a damaged comment that stops the snapshot. |
| Alternative 1: send supervisors the existing `look` view plus grants | One change of header, no new projection. Cuts the client's read from 69 MB to about 11 MB. | The server still builds the whole snapshot for each read, so its memory and time do not shrink, and `look` lacks `own_report_sequence` and the missions that `reclaim` and `source` read. |
| Alternative 2: retire or window settled history in the snapshot | Bounds the growth itself. | It changes what `show` means, hides or deletes records nobody asked to lose, touches the web, and its rule is the commander's to set; raised below, not built. |

## Smaller alternative

Alternative 1 is the smallest change that could work.
It was dropped because it leaves the server building the whole snapshot on every supervisor read, which the external review had named as the limit of narrowing only the transport, and because the fields `reclaim` and `source` read are not in it.

## Meta-pattern design note

Each pattern answers one cause of the stop, in the shape of the [design note template](<../Design Meta-Patterns.md#copy-into-a-design-note>).

### 2. Sufficient state and history

- **Result.** A supervisor transition acts on the same tasks, conversations, sessions, grants and conditions as before. A wrong result that could look right is a transition that sees a revoked grant as absent and releases a slot it should keep.
- **Baseline.** Every supervisor read was the whole 69 MB snapshot, a read of 4.6 s and 69 MB of parsing for fields that fill about 6 MB.
- **Change.** `workers` carries exactly what the callers in the table below read and nothing that grows with comments or wiki.
- **Guarantee.** Every field equals the snapshot's field for the same viewer, arrays in the same order. The key set is fixed by a test, so adding or dropping one is a decision.
- **Experiment.** The differential test runs three viewers against one workspace with a question, a reading and a task. The damaged-comment test shows the view reads no comment.
- **Exit.** The full read stays for `show`. A discrepancy found by the differential test stops the change; a new field a caller reads is added to the view and the test together.

### 3. Selective, deferred and incremental work

- **Result.** A read of the board's work state costs the work state.
- **Baseline.** The server projected 10 844 comments, 944 proposals and 4 189 journal entries for each supervisor read, 11.4 s in a debug build.
- **Change.** The view is SQL over the tables the callers read. `worker pass` read all comments for the ids of its `worker-limit-*` notices; it now reads those ids for its task conversation.
- **Guarantee.** A notice is found by its key, which is a request key and so unique in the workspace, so a lookup on the task's own conversation finds the notices the whole-snapshot lookup found. The limit-notice flow tests in `command_test/worker_helpers.rs` run `pass` over posted notices and a refused notice.
- **Experiment.** On a copy of the live store at 10:44 KST, in a debug build, the view is 11.2 MB, takes 1.95 s and peaks at 90 MB of memory, and the whole snapshot is 69.3 MB, takes 11.4 s and peaks at 205 MB. What remains in the view grows with the tasks: their reports, revisions and assessments are 6 MB of the 11, the missions 0.9 MB, and each thread's message coverage reads that thread's comment ids and digests. The board's later polls use a narrow refresh built without the whole snapshot: on the same fixture board of six 40 KB comments the complete board is 326,376 bytes in about 64-76 ms and the refresh is about 46.8 KB in about 38-59 ms; adding another 40 KB comment and six task revisions with 5 KB requirements grows the complete board by over 30 KB and 20 KB while the refresh stays within 2 KB (the test also shows a damaged old-middle comment stops the whole snapshot while the refresh succeeds, a new 40 KB worker message is delivered to the open conversation, and the open-conversation refresh stays under the board). Its 1 MB/s browser check over a 12.5 MB comment board measures the complete board at 12,565,229 bytes and 3.2 s against a 42,889-byte refresh in 41 ms, updates the board without the reconnect banner, keeps every refresh under 250 KB, and keeps the open conversation refresh under 300 KB. The open conversation delivers full 30/40/40,000/40,000/50/60-character rows across two polls in both the no-AC-After first refresh and an existing-cursor >64 KiB update, including a 40,000-character amendment, and never emits a 513-character selected row or advances a cursor over an undelivered row.
- **Exit.** Nothing is deleted. The old reads remain for the callers listed as staying; the complete board still serves the first page load while later polls ask for the narrow refresh.

### 4. Multiple resolutions

- **Result.** Each reader gets the resolution its job needs, and a reader that cannot hold the whole can name what to leave out.
- **Baseline.** Resolutions existed for pages (`first`, `board`, `look`, `stats`), one task (`task`), the seat (`seat`) and the queue (`decision_view`), but none for supervision and none for the human whole read.
- **Change.** `workers` for supervision. `show --omit SECTIONS` for a person who must read the whole record set past its bound. The MCP bridge reads its thread's task narrowed and takes its board lines from the `look` view.
- **Guarantee.** `omit` removes only whole top-level sections, never `journal`, `actor` or `schema`, and the answer lists `omitted`, so a partial read is not mistaken for the whole.
- **Experiment.** `a_reader_over_the_bound_can_leave_sections_out_and_the_answer_names_them` runs it over HTTP and through the CLI. The MCP tests run the bridge against a real server.
- **Exit.** `omit` is the one part that adds a capability; it can be deleted when a windowed whole read exists.

### 1. Tolerance and error budgets

- **Result.** The bound is a budget whose half-way point is visible on the board before reads fail.
- **Baseline.** The bound had no early signal; the service log showed the failure after it began and the board showed nothing.
- **Change.** When a whole `state` response (the full snapshot, with no task, session or `omit`, and not a `304`) is already encoded, the service records that exact byte length. At half the bound it shows `snapshot budget` with the size, the largest encoded sections, the growth per day from samples at least half a day apart, and the days left. Samples are kept at most once per 30 minutes with the interval's largest whole-response size, so rapid reads cannot evict the growth baseline. When no whole read has supplied a fresh exact reading for 30 minutes, the periodic loop instead sums stored record bytes in one bounded SQL read transaction and shows a row beginning `Estimated from stored records`, with stored-byte section estimates and no pace or days left. A fresh exact reading is never overridden; after its 30-minute validity the estimate may replace or clear it. An estimate failure shows `The snapshot could not be estimated: ...` rather than a smaller number. The condition goes when the size falls back.
- **Guarantee.** The exact length is the encoded body bytes counted while sending, not a second serialization pass; section sizes are counted on the same value only at or over half. The board row is written before sample persistence, and sample or estimate failures never fail the reader. Samples are written atomically. The estimate uses `OCTET_LENGTH` over: comments — `workspace_comments` bodies and sources, latest `workspace_amendments` bodies and sources, `workspace_acknowledgements`; wiki — `workspace_proposals`, `workspace_publications`, `workspace_reviews`, `workspace_dispositions`, `workspace_wiki_dismissals`; journal — `tasks`, `missions`, `journal`, `workspace_report_gates`, `workspace_retros`; other stored view records — sessions, threads, grants, commissions, frames, questions, interpretations, deliveries, readings, promises, message outcomes, partitions, drafts, repositories, schedules and terminal openings. It allocates no view and omits derived projections, rendered wiki HTML and file-backed publication content. A fixture asserts the estimate is at least half the encoded snapshot size and at most three times it, and the row labels it as an estimate. Restart clears `health.json` while the sample log persists. `AC_BUDGET_LIMIT` and `AC_BUDGET_FIRST_SECONDS` remain test overrides.
- **Experiment.** `budget::tests` cover exact half-bound, odd-bound and fallback clearing, the 12-hour growth baseline and once-per-interval sample throttle, fresh exact suppression and stale estimate replacement, a damaged record row, a missing table, exact recording without a store, a broken sample log that still keeps the row, and the stored-record calibration; `the_monitor_never_builds_a_snapshot` fixes the absence of a snapshot call in the monitor. Service tests check `the_exact_sample_is_the_raw_whole_response_length`, `a_damaged_comment_still_allows_the_bounded_estimate_without_an_exact_read`, `a_snapshot_over_half_its_bound_is_shown_on_the_board_with_its_size_and_sections`, and `a_missing_estimate_table_is_reported_as_an_estimate_error`.
- **Exit.** The estimate is a labelled proxy; when the 14-day retention window lands, the SQL estimate must apply the same window or it will overstate. If a cheaper exact size becomes available, the estimate query can be deleted.

### 5. Separation, concurrency and recovery

- **Result.** A loop that keeps failing is shown on the board and removed at its first success, even when the store is the failing part. `every` runs every loop of the service, among them the resume tick, worker start, landing and delivery.
- **Baseline.** `every` logged the first message of a failure to stderr and nothing else; the board stayed green while waiting work stopped.
- **Change.** After 30 seconds of consecutive failure `every` shows `service loop: WORK` with the error text and the time it began. The first success removes it. The rows live in `health.json` and never in the journal.
- **Guarantee.** One lock owns the set and every write carries every row, so a loop recovering cannot remove another loop's row. A loop's row that changes text is rewritten at most once a minute, the budget row is written at once, and an unchanged row is not rewritten. The file is cleared at start, so no row outlives its process.
- **Experiment.** `clock::tests` run `every` with a pass that fails and then succeeds and read the board. `health::tests` run the 30-second boundary, two failing loops with one recovering, any error text, a changing row, a restart with a row present and an unwritable root. `a_condition_the_controller_keeps_reaches_the_board_and_a_restart_clears_it` runs the real service.
- **Exit.** A reading in the journal would give a duty occurrence an owner; the file shows no occurrence, as the upgrade marker does, and a person reads it on the board. Revisit if main should be woken for it.

## Full-snapshot callers

Every client call that reads the route `state`, and what each does now.

| Call site | Reads | Now | Why |
|---|---|---|---|
| `worker/resume.rs` tick, `worker/sweep.rs` | `journal.tasks` with sorties and reports, `conditions` | `workers` | Runs every two seconds inside the service. |
| `worker/pass.rs`, five reads | threads, tasks, sessions, grants, conditions, `actor`, `own_report_sequence`; limit notices | `workers`; notices by SQL | One pass per worker, each from the starter's credential. |
| `worker/limit_recovery.rs` | task and sortie, route, grant, reporting actor, sequence and conditions | `workers` | Rechecks recovery authority and updates or clears the limit warning. |
| `worker/reclaim.rs` return to ready and return threads | tasks with revisions, threads | `workers` | Needs the task's last revision and its conversation's basis. |
| `worker/trust_alert.rs`, `worker/mod.rs` start and trust | questions, threads, sessions | `workers` | The thread's whole `basis` is compared before a request is dropped. |
| `worker/machines/host.rs` register, trust, finish | sessions, grants, threads, tasks, missions | `workers` | The other host requests read `seat=true`. |
| `worker/seat.rs`, `worker/machines/pull.rs` | seat rows | `seat=true` | Already narrow. |
| `landing/serial.rs` queue | decision inputs | `decision_view` in process | Already narrow. |
| `workspace/mcp.rs` | one thread's rows and the board lines | `state?task=THREAD`, board lines from `look` | A thread that is not a task falls back to the whole snapshot. |
| `workspace/mod.rs` `inbox` | the session's threads | `state?session=` | Already limited to the session's own history. |
| `workspace/mod.rs` `task`, `look`, `task-sources` | one task, the board | `state?task=`, `look` | Already narrow. |
| `workspace/mod.rs` `show` | everything | whole, with `--omit` | It is the whole record by contract; it keeps the bound and gains a way out. |
| `landing/manual.rs` `land` | report, thread, main brief, review comments | whole | A person's command. The queue runs the same code on `decision_view`. Moving it to a task read needs the missions, questions and waits that code reads; follow-up with its own check. |
| `task_sources.rs` | the task, else whatever the id names | `state?task=`, else whole | The whole read is the error path of a mistyped id. |
| `.agents/skills/relieve/receiver.rs` | sessions, commissions, delivery, threads, owed replies | whole without comments and wiki | It asks for `show --omit comments,wiki` and, when the installed `ac` predates the option, for the whole. |

## Forbidden states

Each state the change must never reach, and the check that rules it out.

| Forbidden state | Ruled out by |
|---|---|
| A supervisor acts on a field the narrow view dropped, reordered or changed | The differential test: three viewers, every field, arrays in order, exact key set |
| The narrow view reads a comment, wiki body or history row | `the_worker_read_does_not_read_comments_wiki_or_history` damages a comment and the view still answers |
| Two board rows of the controller erase each other | One lock owns the set and every write carries every row; `one_loop_recovering_leaves_the_other_and_the_budget_row_standing` |
| A row outlives the process that could remove it | The service clears the file at start; `a_condition_the_controller_keeps_reaches_the_board_and_a_restart_clears_it` |
| A failing loop adds a record or a revision for each failed pass | The rows are in a file, never in the journal; a changing loop row is rewritten at most once a minute (`a_row_that_changes_text_every_pass_is_rewritten_at_most_once_a_minute`) |
| An error text the board refuses hides the failure | `any_error_text_is_one_short_line`; a write that fails is logged once and never changes the loop's own error |
| A failure of the store hides the report of the failure | The rows do not use the store; `an_unwritable_root_never_fails_the_caller` |
| A partial read is taken for the whole | `omit` lists what it left out as `omitted`; `journal`, `actor` and `schema` cannot be omitted |
| The warning waits for the bound, waits for a full read, or fails silently | `the_warning_appears_at_half_the_bound_and_goes_when_the_size_falls_back` at exactly half, for an odd bound, and for an estimate that cannot be read; `a_snapshot_over_half_its_bound_is_shown_on_the_board_with_its_size_and_sections` through the real service without a full read; `a_missing_estimate_table_is_reported_as_an_estimate_error` shows the distinct error |
| The budget monitor adds a full snapshot build just to measure | `budget::tests::the_monitor_never_builds_a_snapshot` fixes the absence of a snapshot call and `exact_recording_never_reads_the_store` records a response without a store; `a_damaged_comment_still_allows_the_bounded_estimate_without_an_exact_read` runs the estimate where the full snapshot fails |
| A board refresh rebuilds the full snapshot, sends board-sized bytes, or reconnects on a slow link after a change | `the_screen_refresh_is_small_does_not_grow_with_records_and_reads_no_full_snapshot` (complete board vs refresh bytes, growth bound and damaged-comment difference); `tests/workspace.spec.ts` updates a board over a simulated 1 MB/s link with no reconnect banner and records every refresh |
| The selected conversation keeps old wording when the author corrects a message outside the recent window, skips messages after a closed preview advanced its cursor, returns a 513-character selected row, or treats a preview as full | `the_screen_only_replays_new_edits_of_the_open_thread` checks independent amendment and comment cursors, session scope and conditional reads; `a_closed_preview_is_marked_and_never_advances_a_cursor`, `the_first_refresh_without_a_cursor_delivers_full_messages_and_corrections` and `an_existing_cursor_delivers_a_large_delta_and_middle_corrections_without_skips` chain only server-returned cursors across three polls over the exact 30/40/40,000/40,000/50/60 fixture; `tests/comment-ux.spec.ts` checks the mounted conversation, reopening after a newer preview edit, replies that arrive while closed, a 40,000-character edit saving 40,001, and that a closed preview is not editable as full; the merge unit check covers revision order and every preview transition. |
| The estimate masquerades as exact or overrides a fresh exact reading | `an_estimate_never_overrides_a_fresh_exact_reading`; the estimate row starts `Estimated from stored records` and carries no pace or days left; `the_exact_sample_is_the_raw_whole_response_length` compares the recorded sample with the identity response body |
| A narrow thread read goes through the whole snapshot | `a_task_thread_is_read_narrowed_to_the_task_and_not_through_the_whole_snapshot` damages another conversation's comments and the bridge still answers |
| `omit` is ignored beside another selection or collides with the whole read's tag | The omit test: refused beside `workers`, `seat` and `task`, its own tag |

## Record growth

The services no longer read the comments and wiki that make up 56% of the snapshot and most of its growth, so that growth costs people reading the whole record, not the company's work.
What the `workers` view still reads grows with the tasks and conversations themselves: 11 MB of the 69 MB now, about a sixth of the whole, and read every two seconds by the resume tick.
That remainder is the open part of the measure, and its owner is the commander's retention decision below.
The warning gives them two days at the measured pace, `--omit comments,wiki` reads on past the bound, and the bound itself stays finite.
Windowing or retiring settled history would bound the growth, but it changes what `show` returns or deletes records, and which records may go is a retention rule for the commander.
The numbers for that decision are above: comments 29% of the snapshot, the published wiki 27% (its proposal reviews alone 19%), the journal 20%.
That decision is raised on the task conversation as an open item for the commander, owned by main to turn into a task once chosen; at the measured pace `show` reaches its bound again about 2026-12-25, and the half-bound row appears about two days from the measure.

## Known limits

- The `look`, `first`, the initial `board` read and whole reads still build the whole typed snapshot on the server, so server memory for them has not shrunk; supervisors and the board's later narrow refreshes no longer cause that build. A narrow refresh still carries the derived goals, boards and threads the screen draws plus the open conversation's bounded full-text delivery. New originals are delivered as a contiguous prefix in sequence order, corrections as an independent contiguous prefix in latest-amendment sequence order, and recent tail rows only from the remaining budget; all share one 64 KiB body budget with at least one whole row for any non-empty stream and the newest row always as full context. No selected comment row is truncated or marked preview; closed previews keep the 512-character preview form and `preview: true`. In the screen projection, answered/superseded historical question bodies and grounds longer than 512 characters are shortened and marked `body_preview`/`grounds_preview` (current waiting/yours/stale questions keep full grounds and HTML), and question/answer bodies in `wiki.decisions_made`, proposal and publication decisions are shortened with `question_body_preview`/`answer_body_preview`. Selected proposal `content`/`html` over 64 KiB are omitted and marked `content_omitted`/`html_omitted`; the browser merge keeps the previously held full row for the same digest and full same-version preview text, so no preview is presented as exact Markdown and no held full text disappears. The safe-limit boundary is 64 KiB plus at most three whole boundary rows; HTTP request bodies are capped at 256 KiB, so one comment plus its amendment is at most about 512 KiB (~0.5 s at 1 MB/s, inside the 10 s abort), and a single larger-than-budget row is returned whole alone to guarantee progress. The refresh omits unrelated older comment bodies, proposal reviews, task revision requirements, report evidence, cited source history or journal entries.
- The periodic budget estimate sums stored record lengths without building a view; it omits derived projections (threads, boards, goals, links, history), rendered wiki HTML and file-backed publication content, and counts stored sources and amendments approximately. It is labelled as an estimate, never overrides a fresh exact reading, and uses one transaction and the same schema gate as the snapshot.
- When the 14-day retention window lands, the estimate must apply that window too, or a live estimate will report bytes the snapshot would no longer include.
- The manual `land` command still reads the whole snapshot, for the reason in the table; the relief receiver asks for it without comments and wiki.
- A pass that hangs instead of failing never reports, because the board row follows failures; the loop's own timeouts are what bound a hang.
- A server that predates `workers` answers with the whole snapshot; a client notes that once and continues.
- The `workers` view still grows with the tasks' own records and with each thread's coverage read; slimming task rows to what the callers read is a follow-up that changes row shapes, so it needs its own differential check.
- The growth pace comes from exact whole-response samples at most once per 30 minutes; the stored-record estimate row carries no pace or days left.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| The `workers` view equals the snapshot's rows for every field supervision reads | Handwritten | It compares a SQL projection with a Rust projection over a real store; no model of either exists | `the_worker_read_holds_every_field_supervision_reads_exactly_as_the_snapshot_does` fails if a field is dropped, reordered or changed; `the_worker_read_does_not_read_comments_wiki_or_history` fails if the view reads a comment |
| `omit` removes only named top-level sections and says so | Handwritten | HTTP query parsing and CLI arguments are outside any model | `a_reader_over_the_bound_can_leave_sections_out_and_the_answer_names_them` |
| A loop shows after 30 s of failure, once, and clears at its first success | Handwritten | It joins a wall clock, one process-wide lock and a file | `health::tests::a_loop_that_keeps_failing_is_shown_once_and_removed_at_its_first_success`, `one_loop_recovering_leaves_the_other_and_the_budget_row_standing`, `a_new_process_clears_what_the_last_one_left_and_an_unwritable_root_never_fails_the_caller` |
| The budget row appears at exactly half the bound, clears on fallback, and never builds a snapshot to measure | Handwritten | It joins HTTP encoding, a process clock, files and a SQL read transaction | `budget::tests::the_warning_appears_at_half_the_bound_and_goes_when_the_size_falls_back`, `exact_recording_never_reads_the_store`, `the_stored_record_estimate_is_a_bounded_fraction_of_the_encoded_snapshot`, `the_monitor_never_builds_a_snapshot`; service raw-body and damaged-store tests |
| A board poll after the first load shares bytes proportional to the board's records | Handwritten | It compares a narrow HTTP refresh with the complete board on the same store and a simulated slow link across the browser boundary | `the_screen_refresh_is_small_does_not_grow_with_records_and_reads_no_full_snapshot`; `tests/workspace.spec.ts` |
| A selected conversation cursor skips an undelivered row, a correction is lost, or a preview is edited as full | Handwritten | It compares accumulated browser/HTTP rows, byte-for-byte, over three polls against the store, with a real browser edit over 40,000 characters | `the_first_refresh_without_a_cursor_delivers_full_messages_and_corrections`; `an_existing_cursor_delivers_a_large_delta_and_middle_corrections_without_skips`; `a_closed_preview_is_marked_and_never_advances_a_cursor`; `tests/comment-ux.spec.ts`; `tests/workspace.spec.ts` merge checks |

The [large proposal delivery review](<reviews/Large Proposal Delivery.md>) records the missing-body failure and its browser boundary check.

## Recommendation

Adopt the `workers` view, the two board rows and `show --omit`, and leave retention to the commander.
The assumption most likely to change it is the pace of growth: if records grow faster than 32 MiB a day the warning's two days shorten, and a windowed whole read should come before the next installation of a larger bound.
The original requests are the task's requirements and the commander's 09:12 words as quoted by main, "메타패턴 핵심원칙 이용해 잘 고치자".
Raising the bound to 256 MiB, installed as `6f42a154`, stays as the finite ceiling.

## Acceptance

A result could still pass while violating the request if a caller kept reading the whole snapshot, if the narrow view dropped a field, if the warning fired only when someone ran `show`, or if a row never cleared.
The table above names every caller and the reason each stays.
The differential test fails when a field is dropped, reordered or changed; the damaged-comment test fails if the view reads comments; the board tests fail if a row stays after recovery or after a restart.
The monitor never builds a snapshot to measure: exact bytes come from an already-encoded whole response and the fallback is one bounded SQL read. `the_monitor_never_builds_a_snapshot`, `exact_recording_never_reads_the_store` and the damaged-store service test fail if that regresses, and exact samples are checked against the raw identity response length rather than a parsed body.
The checks this replaces: none; the `worker pass` comment lookup moved from a field of the whole snapshot to a store read, covered by the existing limit-notice tests.
The unique fault of each new handwritten test is in the rule placement table; the two retained full-read tests for `show` and the response limit catch what none of them can, a whole read over its bound.
