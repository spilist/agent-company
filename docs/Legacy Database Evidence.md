This record supplements the [legacy audit](<Operating Coverage.md>) with a read-only inspection of SQLite state snapshots under `~/.cache/ceal-orchestration` on December 10, 2026.
The databases were opened with SQLite URI `mode=ro&immutable=1`, without executing legacy code or writing to the legacy tree.
An immutable open can omit uncheckpointed WAL contents; counts and negative searches below are bounded observations, not complete historical coverage.

## Search scope and interpretation

The inspected `state/events.db` contained 64,833 `events` rows, 84 `session_input` rows and one `session_input_source` row.
The inspected `state/room/archive-identities.sqlite` contained 3,273 archived message rows.
A case-insensitive literal basename scan compared the 247 enumerated non-test bin sources against `events.subject`, `events.ref`, and archived room message `text`.
It produced candidate mentions for 97 source paths in events and ten in room messages, 102 distinct paths in either source.
Some names, including `run.sh`, are ambiguous, and the scan matches substrings; symlinked names may refer to the same implementation.
All 751 path-attributed candidate excerpts across the 102 paths were screened in pages, with up to 140 characters shown around the first basename occurrence in each row; selected stronger cases were then read in the retained full database row.
No candidate excerpt remains unscreened in these two columns and this immutable view, but full row context was not individually reviewed for every match in this initial screen; the subsequent range reviews are described below.
The 751 path-attributed occurrences include duplicate events, overlapping names, references to tests and ambiguous basenames, so they are not 751 independent observations or verified calls.
A second keyword filter selected 94 fragments mentioning execution, failure, or related terms for additional review; the screening cannot establish that these contain all useful evidence.
The other 145 names lack a basename hit in these fields and this immutable snapshot; their use is unknown, not disproved.
Encoded content, other databases, different names, and any omitted WAL data were not searched.

Other inspected state stores contain 621 `notification` and 44 `batch` rows in `main-watch-delivery.sqlite`, 13 Slack decision DM rows, 61 turn states and 11 turn-ask rows; `main-slack-cycle.sqlite` had no in-flight rows in this view.
Those counts describe retained data, not successful delivery or use by each individual helper.

## Examined examples

| Device and location | Observation and limit |
|---|---|
| `bin/admin-smoke.sh` | `state/room/archive-identities.sqlite`, `messages.id = narnia2.99436`, records a worker reporting a smoke run against an old checkout and asking for a deployed-commit rerun. This is a reported run and stale-result failure, not a claim the rerun succeeded or the commander directly used this result. |
| `bin/pr-review.py` | Archived room message `main.179980` records main's description of the gate arming auto-merge after specific checks, and message `main.63509` discusses its external-review timing. These are contemporary operational descriptions, not proof each described gate execution succeeded. |
| `bin/main-watch.sh` | `state/events.db`, `events.at = 1793840334`, `kind = said`, `subject = d137`, records a proposal to temporarily disable its room relay. Although the database labels the actor `operator`, the text is a question addressed to the operator; it does not establish the operator authored it, approved it, or that the experiment ran. |
| `bin/growthgate.py` | `events.at = 1794472497`, `kind = said`, `subject = d242`, discusses a reported increase-approval weakness and cites source lines. The recorded discussion is not itself an invocation trace or proof of an accepted change. |
| `bin/pr-review.py` | `events.at = 1793854402`, `kind = said`, `subject = d139`, reports that review notifications had not been sent due to incorrect arguments. It is a historical operational report, not a direct notification receipt. |
| `bin/tree_gate.py` | `events.at = 1795391007`, `kind = said`, `subject = d409`, discusses an integration blocked by a code-size limit. The discussion identifies a proposed file change, not proof this particular helper ran. |
| `bin/feedback-triage.py` | `events.at = 1796194180.078`, `kind = told`, `subject = main`, reports a manual rerun after GraphQL quota exhaustion found no new work. This is an operational report, not a separately inspected execution receipt. |
| `bin/focus_check.py` | `events.at = 1796860942.015`, `kind = replied`, `subject = main`, reports that the changed focus configuration passed the check. The row does not establish what the commander saw or independently verify the check. |
| `bin/partial_retry.py` | `events.at = 1796779402.583`, `kind = told`, `subject = main`, reports an authorized retry for #8502 that read the remaining file and recorded gate status on the same head. It reports a review outcome rather than a directly inspected command trace. |
| `bin/side_watch.py` | `events.at = 1796741090.311`, `kind = told`, `subject = main`, reports a real side-2 idle alert that prompted main to inspect the session and record its condition. This is a reported outcome, not independent proof of every watcher run. |
| `bin/room.py` | `events.at = 1796445943.59`, `kind = replied`, `subject = main`, reports a direct post reproduction that revealed a rejected untyped response, after two uncertain attempts. This is a reported reproduction, not a complete delivery audit. |
| `bin/fresh-eye-review.sh` | `events.at = 1795670955`, `kind = landed`, `subject = landing-record-true: lander reply (main)`, reports a `--collect-only` run on the candidate tree. It is a bounded check, not proof that a scheduled production review ran. |
| `bin/pr-review.py` | `events.at = 1795853659`, `kind = answer`, `subject = ci-side-2.30378`, reports an unauthorized gate run. A later row with the same at, kind and subject corrects the claim that its log proved a merge; the gate that actually merged #6735 was not shown. |
| `bin/pageshot.sh` | `events.at = 1796087712.956`, `kind = told`, `subject = main`, reports a session-page screenshot and a mismatch between the page and the operator's report that a remote side had restarted. It is a reported screenshot and identified regression, not proof of every page's use. |
| `bin/slack_dm.py` | `events.at = 1796066482.05`, `kind = told`, `subject = main`, reports a dev Slack decision DM and attributes a confirmation to the operator's comment `c659`; the comment itself was not independently read here. The row ties the outcome to this path but is a report of the operator's response. |
| `bin/retro/run.sh` | `events.at = 1796692083.513`, `kind = told`, `subject = main`, reports that the retrospective instruction omitted the script and a collection attempt failed on imprecise timestamps; `events.at = 1796693393.421` reports publication with eight verification discrepancies. These are reported failures and results rather than a separately inspected original run. |
| `bin/job.sh` | `events.at = 1796647685.548`, `kind = replied`, `subject = main`, reports a `settle` operation reducing the blocked-job count from 76 to 63. The explanation lists 12 settled and 63 remaining, so the numbers do not by themselves reconcile the full count change. |
| `bin/notes-law.sh` | `state/room/archive-identities.sqlite`, `messages.id = narnia3.12037`, reports that its stop hook failed seat sessions on a charter line. This is a worker's incident report, not a measured frequency for every session. |
| `bin/check-script.sh` | `events.at = 1796338354.875`, `kind = woke`, `subject = main`, reports a `--suite-once` invocation stopped with SIGTERM and no error output; completion was unknown. |
| `bin/admin-browser.sh` | `events.at = 1796044000`, `kind = ask`, `subject = narnia5.1971588`, reports that a revoked test-session credential caused the tool to exit before the journey started. This records an observed obstacle, not a successful browser session. |
| `bin/seat-replies.py` | `events.at = 1796019382.971`, `kind = told`, `subject = main`, reports using the helper to count recent idle sessions while following up an operator request attributed to `c745`. The row is a reported read; the original operator comment was not independently read in this database pass. |
| `bin/pr_ci.py` | `events.at = 1796186128.385`, `kind = told`, `subject = main`, reports 22 gate-passed PRs unable to merge after goal-first CI cancellation and identifies the relevant code. This is a reported operational failure, not a direct receipt for each cancellation. |
| `bin/fresh_eye_facts.py` | `events.at = 1796216275.121`, `kind = replied`, `subject = main`, reports that an import change broke the board constraint line and that a repair job was started. This is a reported failure, not an independently reproduced run. |
| `bin/growthgate.py` | `events.at = 1794703834`, `kind = landed`, `subject = retrocut: measured by bin/growthgate.py `, reports a size measurement against a named revision. This is a recorded measurement claim, not independent proof of the tool output. |
| `bin/promise.py` | `events.at = 1796638699.439`, `kind = told`, `subject = main`, reports binding an existing promise to a seat issue after two manual corrections. The report attributes the automatic settlement rule to this helper; it does not show an independent subsequent automatic settlement. |
| `bin/room.py` | `events.at = 1796378519.561`, `kind = replied`, `subject = side-3`, reports running the unread command and finding no new direct messages. Repeated `woke` entries instructing the same command do not by themselves demonstrate each execution. |
| `bin/side_thread_bind.py` | `events.at = 1796783449`, `kind = answer`, `subject = side-3.290028`, reports binding a new session to side-3 using its remote path. This is a reported binding, not a separately inspected receipt. |

The source is an index of derived operational events and room messages, not a direct attribution system for every legacy device.
A source row's `actor` or a filename mention alone does not establish who made a request, whether the current revision ran, or its value to the commander.
After this excerpt screen, the separate [A–F](<Legacy Bin A-F.md>), [G–P](<Legacy Bin G-P.md>), and [Q–Z](<Legacy Bin Q-Z.md>) inventories examined the full retained matching rows for their respective names and record additional findings there.
The retained event fields themselves can be truncated, and the immutable view can still omit WAL data.
