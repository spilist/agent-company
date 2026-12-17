---
profile: design
---

Idle workers and empty slots should offer the next independent work without re-selecting held work.

## Existing practice

The legacy runtime picked a seat's next work in `seats/next-work.mjs` (`freeWork`): a row was eligible when it was open, had holder `-`, had no open sub-issues and did not start with hold; the seat saw up to eight rotated candidates while its held items were not offered again. That file was read and not run.
In ac, [journal phases and thread holds](<../../crates/ac-cli/src/journal/Journal Contract.md>) are the equivalents: a task is ready, running, waiting, reported, accepted or cancelled, and `hold` keeps automated input waiting in a conversation.
Slots are local worktrees (`ac slot list`); a released slot is empty and a held slot is never taken.
A start of a task is refused while a local slot or an open peer reservation still holds it (`resume::already_held` over `resume::held_all`); the journal keeps that task ready, so the offer reads the same ledgers to stay out of its way.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| Journal projection + `ac workspace look` text line | Candidates, held work with grounds and idle time appear in `show` and in one terminal line; slot count is read locally where the slots exist. | `stats.rs` already projects journal records into `show` for the company index with sourced numbers only. |
| Web board only | The page can draw candidates, but a terminal worker cannot read them without a browser, and the acceptance names the installed `ac workspace look` screen. | The acceptance criterion in the task requirements. |
| A new workspace operation that assigns work | Assigning from the projection would need the assign authority a worker lacks and would bypass `manage`; the board only offers, main assigns. | The worker grant is `work` on one task only. |

## Smaller alternative

No new operation: render candidates in `show` and `ac workspace look` only, never assign from them.
That is the change; a smaller variant that listed candidates in `show` without the `look` line was dropped because condition 3 requires the idle time in one situation-board place that a terminal can see.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| Given an opening, the journal offers ready, untaken, unheld work with an idle worker and no open predecessor question. The CLI checks local capacity with `vacancyNote`. | Lean | | Process test with an independent task, a held task and full, open and unreadable local inventories |
| Idle seconds never go negative and are counted from the latest finished or waiting report | Lean | | Process test with fixed timestamps |
| Journal and thread document parsing (phases, hold records, question answers) into the projection inputs | Handwritten | Lean proves the selection rule from declared facts; SQLite and JSON parsing are outside the model | Markdown boundary test in the workspace domain |
| Ready work a start still holds, or whose slot and peer ledgers could not be read, is held work and reads as such on the goal (`workLabel`, `offerable`'s held input) | Lean | | Process test: an earlier start's slot and a peer registration hold two tasks, an independent task stays a candidate, both return after release and unread ledgers offer nothing |
| Which slot or reservation holds a task, and its grounds and next action (`resume::holder`, `Holdings::of`) | Handwritten | It matches ledger rows by session name or recorded task; the seat loop records the same grounds | The seat test reads the same grounds as its reason |

## Recommendation

Project `idle_offer` from the journal, threads and questions like `stats`, expose it in `show`, and print the same facts from `ac workspace look` with the local slot count.
ac has no task dependency field, so an incomplete predecessor is an open question or a waiting phase on the task; that is recorded here and in the projection, not invented.
The board reads the slot record as last saved without waiting for a claim, the peer ledger once, and each held slot's worker record; held work names its kind (`waiting`, `hold`, `slot`, `peer` or `unread`), holder, grounds and next action, and the goal row carries the same hold; a thread hold on the task's own conversation is listed first with its own grounds, and the goal row, its pulse and the three-hour check then point to that recorded wait; otherwise the goal row names the start. Times in the grounds are UTC and say so. The slot record's stamp, the peer ledger counts and the seat reason are part of the conditional read, so a release or a finished reservation ends a 304.
The journal supplies candidates conditional on a free slot.
`look` qualifies each candidate with the [local slot count](<../../crates/ac-cli/src/slots/Slot Contract.md#storage-and-bounds>) under this CLI’s configuration, which can differ from the controller’s.
A full inventory withholds local pickup and an unreadable one leaves local availability unknown.
The [slot review](<reviews/Work Slots.md#configured-capacity>) records the count reduction and recovery checks.

## Acceptance

The held-PR replay process test (idle worker receives a candidate, the held diagnosis is not re-selected) passes; `ac workspace look` on the installed build shows candidates, held grounds and idle time in one place with sourced numbers only; `make verify` passes.
