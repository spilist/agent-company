This record covers the 2026-12-20 daily review. The 09:01 reading listed 143 changed test paths. At ce98085e there were 153, with 142 from the earlier list and 11 additional paths. The counts track files. A disposition needs the specific fault and the result that exposes it.

## Checked changes

| Path | Observation |
| --- | --- |
| `crates/ac-cli/src/workspace/store/seat_view.rs` | The deleted assertion checked a literal. Truncating the projected commit to 39 characters failed the real value check both before and after the deletion. The report ID comparison also remains. |
| `crates/ac-cli/src/workspace/landing/supervisor_tests.rs` | Without the queue-mode guard, the old case still refused the request because the report already had a comment and the commit had exhausted its allowance. The new case failed on the missing guard and lets the queue retry the same unused report and commit once. |
| `crates/ac-cli/src/workspace/landing/screens/capture.rs`, `crates/ac-cli/src/workspace/landing/screens.rs` and `crates/ac-cli/src/workspace/look.rs` | Reversing the two enforcement flags at 20b770c3 escaped the retained tests. The shared comparison now checks the candidate before recording and again when reading. A broken base with a passing candidate can be recorded. A broken candidate cannot publish a comparison, and a saved failure cannot be reused. Both reversing the checked side and checking on read alone failed the new case. |

With one cargo test filter over the landing screen, look-rule, supervisor and seat-view tests, the test binary finished in a median 1.74 s at ce98085e (7 tests, three runs), 1.52 s at 20b770c3 (6 tests, three runs) and 1.18 s on this candidate (5 tests, three runs). The retained storage-boundary case now rejects a failed candidate before recording while the suite is smaller than before. During a fixture comparison each side reports failed rules to the comparison without printing its temporary staging folder as `Captured into`; a standalone look still prints its final capture folder.

## Carried

| Path | Outcome still to establish |
| --- | --- |
| `crates/ac-docs/src/docs/model_tests.rs` | Detect an omitted decision record even if the product and its test share the same path selector. |
| `crates/ac-docs/src/docs/tests.rs` | Detect a missing directive independently of the surrounding prose. |
| `crates/ac-cli/src/workspace/client.rs` and `crates/ac-cli/src/workspace/command_test/response_limits.rs` | Use a small injected limit and read plain and compressed bodies at the limit and one byte over. |
| `crates/ac-cli/src/workspace/command_test/migration.rs` | Share the schema-version expectation while retaining each migration's content checks. |
| `crates/ac-cli/src/workspace/command_test/worker.rs` | Detect missing instructions in a worker launch while allowing wording changes. |
| `crates/ac-cli/src/workspace/command_test/worker_exit_test.rs` | Observe preservation of a pending edit when input state is unknown. |
| `crates/ac-cli/src/workspace/command_test/premortem.rs` | A fallback name can hide a missing recipient. Check the actual operations conversation. |
| `crates/ac-cli/src/workspace/landing/repair_tests.rs` | Retain the cap after a commit change when removing overlap with the supervisor path. |
| `crates/ac-cli/src/workspace/worker/machines/tests.rs` and `crates/ac-cli/src/workspace/worker/rotation.rs` | Detect a parsed reset time dropped before selection. |
| `crates/ac-cli/src/workspace/delivery/receipt_facts.rs` | The [274 samples](<Delivery Receipt Facts.md>) cover a bounded set. Check an off-main row without an answer and one acknowledged by the current main session. |
| `crates/ac-cli/src/workspace/command_test/peer_start.rs` | Compare the single-worker rule with two eligible independent tasks and two free slots. |
| `crates/ac-cli/src/workspace/command_test/first_read.rs` and `web/tests/conversation-fold.spec.ts` | Check an ended discussion without a task and its return after a new post. |
| `crates/ac-cli/src/workspace/worker/seat_policy_tests.rs` | Distinguish work that only mentions a screen from a visible change described without those terms. |
| `web/tests/decisions.spec.ts` | Keep empty and long decision lists observable through the real screen. |
| `web/tests/first-screen.spec.ts` | Check that submitting a new request and handing it to a new lead still reach the intended conversation. |
| `web/tests/phone-keyboard.spec.ts` | Detect a dropped or doubled key during fast sequential input. |
| `web/tests/repositories.spec.ts` | Check the desktop path back from another repository after narrowing the mobile case. |

These candidates are separate from the specific negative-assertion entries carried by 5b034c01 even where a file path appears in both lists.

## Review baseline

The reviewed commit remains 068dbb3b. The separate carry proposal at 5b034c01 owns 60 open entries and 17 unlocated candidates. At 20b770c3 all 60 entries still match their expected occurrence counts. Only 21 appear in the 153 changed paths. The other 39 and the 17 unlocated candidates stay with 5b034c01, and the reviewed commit must not advance until that change lands or transfers those 56 items. The unchanged registry at 20b770c3 does not display those carry entries.
