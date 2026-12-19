Independent review of the [reviewer runs design](<../Reviewer Runs.md>) at its design and shipment boundaries.

## Design

Two pairs of fresh read-only reviewers examined proposals `reviewers-propose-1` and `reviewers-propose-2` on the task thread. Both pairs returned `block`; their delivered results and the parent dispositions are recorded as comments and `review` records on task `ws-main-1219-reviewers` (`reviewers-design-review-intent-1`, `reviewers-design-review-state-1`, `reviewers-design-review-v2-intent-1`, `reviewers-design-review-v2-state-1`).
The [design v3 addendum](../Reviewer Runs.md) resolves every finding as Act Before Ship:

- Read-only boundaries are enforced by per-CLI flags: Codex read-only sandbox, Claude only `Read,Grep,Glob` with editing/writing tools denied and hooks/settings/MCP excluded, OpenCode Plan agent write refusal observed on 2026-12-19; before/after HEAD and ignored-status digests are tamper evidence. (F1, R3)
- Worker settings resolve through one shared `worker_setting` (environment first, `workspace.env` fallback for worker and Overlord keys) used by start, rotation, survey, list, reclaim and reviewer; the child is built by `Binding::command` and receives only its verified provider key/config. (F2, intent F3, R5)
- `--subject` pins proposal id+digest (resolving stored immutable content and appending it) or the exact full commit at `HEAD`; prompt, skill and tree digests are rechecked after the run. (F3, SR-4)
- A bounded `worker-reviewers.sqlite` ledger records `started`, `posting`, `succeeded`, `failed`, `timeout`; validated results are saved before comment publication, same-id retries never spawn another reviewer and resume only missing parts, and stale `started` rows reconcile to failed. (F4, SR-3)
- Per-CLI output schemas fail closed on nonzero exit, timeout, output limits, broken/partial JSON, error events, missing session/model/tokens/result; chunks reserve wrapper bytes and no receipt is returned until every part is posted. (F5, SR-5, R4)
- Reviewer capability is data on the Worker registry and feeds the existing rotation eligibility input, so unsupported CLIs consume no cursor turn; automatic selection uses the same Overlord quota decisions and named selection works without Overlord. (F6)
- Local ledger rows are the verified reviewer records; comment markers are unverified cross-store display, and `/usage` reads only ledger rows. (F7, SR-6)
- The critique skill and references are a required immutable snapshot; missing or unreadable skill fails the run with a failure comment and no receipt. (intent F2, R2)
- Acceptance requires two fresh reviewer runs with distinct contexts and receipts for the shipment review records and two distinct `internal_passes` references, including an actual Codex opengateway run from a cleared worker shell using the shared settings fallback. (intent F-1, R1)

## Shipment

Shipment review records for the reported commit are kept on the task conversation as the successful `ac worker reviewer` comments and their `review` records, as the member workflow requires.
