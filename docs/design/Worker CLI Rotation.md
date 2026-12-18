---
profile: design
---

Workers need a machine-local choice of CLI without asking main to pick one. The [worker contract](<../../crates/ac-cli/src/workspace/worker/Worker Contract.md>) describes the launcher.
The [native observation qualification](<reviews/Native Worker Observations.md>) covers the later Muse and OpenCode adapters and their remaining deployment limits.

## Existing practice

The legacy `~/.cache/ceal-orchestration` carrier policy rotates configured carriers and keeps confirmed exhaustion separate from unknown observations. Overlord's `/api/quotas` already collects account observations; it returns its cached value immediately and refreshes asynchronously on demand. The worker launcher uses the local Overlord and a local work slot.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| Machine configuration and Overlord quota | One account per supported CLI; a SQLite transaction serializes selection for starters sharing a store. Unknown quota cannot prove credit is available. | Worker rotation adapter and Overlord quota collector. |
| Explicit agent on every start | Smallest change but shifts rotation and disabling to every caller. | Existing `ac worker start` interface. |
| Legacy carrier policy | Established exhaustion handling, but operates its own carrier commands and state instead of the worker launcher and its account observations. | `design/carrier-policy.md` in the legacy runtime. |

## Smaller alternative

Round robin without quota or identity checks was considered; it would send work to exhausted accounts or attribute one account's observation to another login.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| Select the next enabled available entry, wrapping after the cursor | Lean | `Rotation.lean` holds the rule. | Generated rule comparison; singleton and two-entry proofs; worker adapter tests. |
| Serialize cursor updates | TLA+ | `Rotation.tla` models cursor locking; SQLite supplies the implementation boundary. | Concurrent starters against a temporary database. |
| Decode quota data and match account identity | Handwritten | JSON and provider files are external, and the upstream feed does not promise availability or freshness. A failed transport or missing account array yields no observations. | Adapter tests for unknown, exhausted, stale and mismatched data; login change before launch. |
| Preserve selected login at entry | Handwritten | Operating-system process environment and provider login files are outside the model. A login can still change between the final check and the CLI opening its credentials. | Account binding and environment tests. |
| Decode CLI options and freeze a model per launch | Handwritten | Argument syntax, service environment and provider names are external. Existing Lean eligibility consumes the resulting launcher availability. | Cursor and argv process fixtures. |
| Detect native sessions and collect usage | Handwritten | The vendored daemon reads OS process handles, terminal state, local provider files and provider output. | Native observer tests and daemon-to-selector fixtures. |
| Decode the Muse balance | Handwritten | The provider defines the JSON object profile and the two required windows with reset times. The daemon advertises the quota collector separately. | Reject missing capability, incomplete or repeated windows and a null profile before launch. |
| Bound local accounts in Overlord | Handwritten | The local cache accepts at most 32 accounts. Built-ins precede extensions so a full extension list cannot starve the native providers. Check for conflicting IDs before truncation. | Overflow fixture with and without a duplicate beyond the cutoff. |
| Admit the OpenCode free route unless same-day local database evidence records a free-limit 429, then require positive Go and start Go-first; open the Go provider only with positive readings at selection and entry | Lean | `quotaAdmits` and `goFallback` are in `Rotation.lean`; `readingFresh`, `freeRouteAvailable` and `goFirst` are in `Rotation/Usage.lean`. | Generated comparison and [local and peer entry trials](<reviews/OpenCode Entry.md>). |
| Offer OpenCode to a peer whose reading carries the configured route and fits same-day free-exhaustion evidence, and skip it in every reservation reply otherwise | Lean | `routeReady` and `quotaAdmits` in `Rotation.lean` decide fit and the reply's added skip; survey `free_exhausted` requires positive Go on an exhausted day; an older peer would run its built-in Go default. | Peer reading fit test including exhausted negative/positive Go; controller reservation test with a mixed old-peer survey, new and replayed, and same-day exhaustion. |
| Only OpenCode needs a route, so only its reading's free route counts, and every CLI without its route (or an exhausted free route without positive Go) is listed for the reply | Handwritten | `routed` names the CLI and `Survey::unrouted` walks the worker registry, which is Rust data; both feed the Lean `routeReady` and `quotaAdmits`, and `free_exhausted` separates pair presence from today's free route. | Fit test with a free route claimed for codex; `unrouted` cases for an old, a missing, a routed and an exhausted OpenCode reading, with Go-positive exhausted left routable. |
| After a failed model listing, choose once more from the committed cursor without that CLI | Handwritten | The listing is an external process run outside the cursor lock; the second choice reuses Lean `choose`. | Process test where the listing lacks the free model and codex is chosen in the same tick. |
| Parse the model pair and require each pinned model as an exact line of the CLI's model list under the start's own configuration (Go-only for a known-exhausted Go-first start) | Handwritten | Environment strings and CLI output are external; any failure excludes alike. | Pair parsing and listing tests; fake OpenCode process tests for a mismatch and a success, and a Go-only listing with same-day free-limit evidence. |
| Refuse a launch record without a valid pair | Handwritten | The record is a file from a possibly older release. | Launch unit test with an older record. |
| Classify each usage event by the role held at its time | Lean | `heldAt`, `usageRole` and `usageOwner` in [the usage rules](../../crates/ac-cli/src/journal/spec/Rotation/Usage.lean) decide the span, role and direct or inherited authority. | Generated comparison; real-request journal test with enrollment, a revoked grant, a handoff and a revoked commission. |
| Read main tenures, work grant spans and children's starters | Handwritten | Tenures come from the delivery bind history and grant times from journal records, read by SQL on every report; provider records give spawn edges. Traversal follows a unique chain to the root and leaves conflicts and cycles unresolved. | The same journal test and a browser fixture with a bound main, a granted standby and its subagent. |
| Read saved observations when a separate writer prevents refresh | Handwritten | SQLite transaction acquisition determines whether the log cursors and quota samples can advance. The process mutex serializes local reports without a separate scheduling protocol. | [Locked read and delayed period switch](<reviews/Usage Period Boundaries.md>) with a held writer and a late browser response. |
| Publish the daemon and retire the old observer | Handwritten | File replacement, the service manager and a live session require operator evidence. | Staged install, fresh Muse turn, refusal of a stale turn and rollback with the old observer. |

## Recommendation

Use the local account IDs reported by Overlord for Codex and Claude, verify them against their login files, and fail closed on unknown quota, except that a checked OpenCode free route starts without a known Go balance and keeps Go closed unless the login's current-UTC-day local database records a typed free-limit 429; then `freeRouteAvailable` removes the free route, positive Go is required, and `goFirst` starts the Go-only configuration and lists only the Go model. Configuration is read after the cursor lock is acquired; an operator edit during a start can race that start's already-read snapshot, while a later start reads the new configuration. A quota read after the collector has been idle can initially be stale; retry after Overlord refreshes.
The daemon binds both Muse allowances to a local profile fingerprint and reports separate Pi and OpenCode Go balances when they differ.

## Acceptance

On each machine, use its own configuration and launch workers without AGENT from both manual and scheduled callers. Observe alternating usable accounts, a skipped exhausted account, and a disabled CLI remaining unselected. Verify the CLI's actual login and exercise a restart and concurrent starts. The present unit and model checks do not establish those real-machine observations.

## Initial independent review

Two fresh reviewers examined commit `f420a142db219a5c90afbd2ec9262b412248f5ad`, one against the commander's original request and first use, the other against integration and failure ordering. Both blocked the full outcome: Muse and OpenCode are not selectable, idle quota refresh can make the first unattended start fail, and no real worker launch on the named machines has been qualified. The technical review also found the configuration-edit race, missing login failure detail, an expired reset accepted as current, and unsupported entries suppressing usable ones. The latter three adapter defects were repaired and the same technical reviewer checked those repairs; the [later trials](<reviews/Worker Discovery.md>) cover the subsequent changes. The reviewers did not inspect behavior on the other machine or run complete end-to-end tests.
