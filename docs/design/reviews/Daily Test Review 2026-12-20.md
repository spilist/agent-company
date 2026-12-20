This record separates the test candidates of the 2026-12-20 daily review that this change completed from those it carries, and it does not move the review baseline.
The review began from 143 changed test paths at 09:01 and read 153 paths at the installed commit ce98085e; both counts are changed paths, not verdicts.
The carried-candidate list and its tooling belong to the separate test-carry change 5b034c01 and are not repeated here.

## Completed

| Path | Fault that still has to fail | Action |
| --- | --- | --- |
| `crates/ac-cli/src/workspace/store/seat_view.rs` | The seat view drops the report ID or truncates the 40-character commit; the neighbouring assertions compare both against the real output. | Deleted the assertion that measured the length of a literal string. |
| `crates/ac-cli/src/workspace/landing/supervisor_tests.rs` | `request_gate_retry` stops refusing a report that has no queue mode. | Replaced the manual-report check with a fresh failed report and fresh commit, so only the mode check can refuse it; before the change the test passed with the check removed, after it fails. |
| `crates/ac-cli/src/workspace/landing/screens/capture.rs` | The candidate side stops enforcing screen rules, or the base side starts failing. | Deleted the test of a two-string helper and declared each side with its enforcement in one loop pair; `finish_capture` in `look.rs` already observes both outcomes. |

## Carried

These stay open with their original reason; none is resolved by this change.

| Path | Reason |
| --- | --- |
| `crates/ac-cli/src/workspace/client.rs` response limit | The 256 MiB constant comparison needs real compressed and uncompressed reads at a small limit and limit plus one. |
| `crates/ac-cli/src/workspace/command_test/migration.rs` | Repeated version-reach assertions can share one helper; per-version data checks stay. |
| `crates/ac-cli/src/workspace/worker/machines/tests.rs` and `worker/rotation.rs` | The first-reset adapter check does not detect a reset time that is not passed to selection. |
| `crates/ac-cli/src/workspace/delivery/receipt_facts.rs` | The 2.74 million sample count is not a sufficiency argument; non-main paths need their own counterexamples. |
| `web/tests/phone-keyboard.spec.ts` | Delayed sequential input, where one key is lost or doubled, is not covered. |
| Rules: peer slot reservation, conversation closing, keyword-based screen priority | Each rule needs its stated purpose checked against an outcome before a test is kept or deleted. |

## Review baseline

The registry baseline in `tools/mutation/registry.json` is unchanged, because no run of the registered mutations backs a higher one.
Items outside the changed paths stay carried until a later review resolves them by path.
