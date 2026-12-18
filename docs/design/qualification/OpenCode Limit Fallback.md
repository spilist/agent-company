This page records the qualification of automatic OpenCode continuation after an observed free-limit 429 and the board reason shown when verified Go continuation is unavailable.
The commander quotation in the task was read only through main's transcription; no independent source verification of it is claimed.
The [worker contract](<../../../crates/ac-cli/src/workspace/worker/Worker Contract.md#opencode-worker-limits>) owns the behavior and the [rotation usage rule](<../../../crates/ac-cli/src/journal/spec/Rotation/Usage.lean>) owns the boolean rule.

## What is checked

The free-first pair and every start-time Go check in `Pair::parse`, `Pair::config`, `entry_config` and `entry_fallback_iff` are unchanged.
`enter` records the actual `OPENCODE_CONFIG_CONTENT` outcome as `entry_go_fallback` before spawning the child.
During a running automatic OpenCode worker, an Overlord terminal `free_limit` observation invokes the same supervisor check from local passes and peer ticks.
The task thread's 2026-12-19 04:55 KST observation by main reported newly started automatic OpenCode workers still stopping on the free-limit dialog before `take`; selection now checks same-day local `provider.free-limit` 429 evidence and chooses the Go model directly or skips OpenCode, while the pre-take recovery path remains for the first failure of a day.
Before any Overlord switch it requires the recorded pair and `go_fallback`, `entry_go_fallback`, a fresh positive Go reading for the bound account, an unchanged login, and the current running task, sortie owner, worker route and grant.
For an automatic OpenCode worker whose initial prompt hit the free-limit 429 before `take`, the same checks apply to a ready task whose primary route is that registered worker with a live grant and no current sortie; the pre-take episode is seeded by task, provider session, kind and `after_seq`, the pass acts `look` instead of typing exit, and positive continuation or a board-visible blocked reason is covered by local and peer fixtures (including a blocked peer fixture with zero model requests).
The local `.worker/.ac/free-limit.json` record is keyed by the existing episode key `worker-limit-<digest>` and serialized by `.worker/.ac/free-limit.lock`.
States are `blocked`, `done`, `failed` and `uncertain`; only `uncertain` retries an episode request, with the identical request id and body, and a busy/not-idle 409 while retrying remains `uncertain` instead of becoming a definite refusal.
Blocked, failed and uncertain episodes publish the worker's own attention reading `Worker <name> free limit` with the reason and claim stamp; condition intent is saved before the board observe, missing or corrupt state forces reconciliation, and recovery, episode end, release or the ended-claim sweep after a hand release retract it. Release and peer finish remove the worker credential only after the board reading is confirmed retracted; when cleanup is contended or fails, they leave the slot held, act `look` with the reason, and retry on the next pass or peer tick.
The fixed continuation text is `Continue from where you left off.` and never resends the original task prompt.
Before automatic selection, the bound OpenCode login's shared local database is read read-only for an `idle` `failed` event with `error.type=provider.free-limit`, `error.status=429` in the current UTC day, normalizing epoch-microsecond and epoch-millisecond `time_created` and applying to legacy `auth.json` logins as well as database logins. With that typed evidence, Lean `freeRouteAvailable` removes the free route from the OpenCode candidate, `quotaAdmits` requires a positive Go reading, and `goFirst` starts OpenCode with `model` and `small_model` set to the paired Go model and only `opencode-go` enabled after entry-time Go/login verification; for a legacy `auth.json` login `launch::begin` also passes the paired Go model to `--model` instead of the free model. Without positive Go, OpenCode is skipped so rotation selects another eligible CLI or refuses with a reason naming today's recorded free-limit and unavailable Go credit. An unreadable database, missing table, malformed data, missing evidence or a collect/parse error leaves the free-first pair unchanged.
Recovery requires the local daemon to advertise `delivery_model:true` in `/api/capabilities`; an older daemon that silently ignores `model` is blocked with the board reason before any switch request.
The ended-claim sweep also retracts a hand-released worker's `Worker <name> free limit` reading using its stored worker credential while the claim is ended and that file remains, then removes the worker credential after the retract succeeds.

The Overlord prompt path sends `POST /api/session/{sessionID}/model` and then `POST /api/session/{sessionID}/prompt` inside one six-second budget.
It checks the remaining budget before connecting, bounds connect timeout by it, shares one eight-second sweep budget by recomputing remaining whole seconds before every retract call, and completes a model switch at the response headers for a 204 without Content-Length on a kept-alive connection; a real OpenCode 2.6.3 private server answered the switch exactly that way.
A definite model refusal sends no prompt; a prompt-side connection failure after a successful switch stays uncertain so the same request id retries, and a timeout, throttling or 5xx also stays uncertain; an idempotent repeat returns the original OpenCode user message.

## Checks

| Surface | Check | Result |
|---|---|---|
| Lean rule and generated Rust | `cargo xtask generate`, Lean theorem `free_limit_fallback_iff`, and the translated-rule sample comparison | `cargo xtask verify` on the candidate |
| Overlord prompt client | `cargo test --manifest-path vendor/overlord/Cargo.toml daemon::input::prompt::tests` — 12 tests including 204 without Content-Length, budget expiry without connecting, and post-switch prompt connection failure staying uncertain | pass |
| Worker supervisor and board process fixture | `cargo xtask rust-test --test workspace-command -- worker_limit` — 21 tests covering positive, negative, stale, reset, other account, provider mismatch, read failure, changed login, missing entry/selection fields, generic limits, refusal, uncertain retry including a busy-409 retry staying uncertain, blocked recovery, new episode, lock contention, held-lock skip, a state race, a capability-absent older daemon, a hand-released slot sweep removing the worker key, pre-take first-prompt free limits (positive and blocked), recovery after a lost/corrupt state file, a refused intent save over clean state, Go-first selection from a same-day free-limit event, refusal of an exhausted free route with today's free-limit reason, selection of another eligible CLI when the free route is exhausted, contended-lock release retrying and clearing the condition and key, contended-lock release with no limit row retrying and removing the key, and a legacy `auth.json` Go-first start entering with the Go `--model` argument and Go-only config | pass |
| OpenCode local free-limit evidence | `cargo test -p ac-agents --lib free_exhaustion` — typed free-limit 429 in the current UTC day in epoch milliseconds or microseconds is evidence, including for a legacy `auth.json` binding; yesterday, other error types, malformed JSON, missing schema and missing database are not | pass |
| Overlord connection failure decision | unit test `workspace::delivery::overlord::tests::a_refused_connection_is_uncertain_for_a_switch` checks switch connection refusal stays uncertain while ordinary delivery preserves its refusal mapping | pass |
| Peer supervisor process fixture | `cargo xtask rust-test --test workspace-command -- peer_limit_test` — three automatic OpenCode peer paths: free limit after take, first-prompt free limit before take switching positive, and first-prompt free limit before take blocked with zero model requests and a worker board reason | pass |
| Rotation authorization decision | unit test `limit_recovery::tests::authority_requires_the_same_live_task_take_route_and_grant` | pass |
| Ended-claim sweep budget | unit tests `worker::sweep::tests::sweep_budget_is_recomputed_for_every_network_call` (injected remaining sequence across one retract and multiple clear calls) and `sweep_remaining_budget_rounds_down_and_stops` | pass |
| Lean pre-start rules | `Rotation/Usage.lean` `freeRouteAvailable` / `free_route_available_iff` and `goFirst` / `go_first_iff` emitted as generated Rust and compared over samples in `workspace/mod.rs` | `cargo xtask verify` on the candidate |

The local process fixture uses the automatic `worker start` path, a real `enter` child producing `entry_go_fallback`, a stand-in Overlord recording every `/api/keys` body, and SQLite-backed workspace state. A selection fixture installs both OpenCode and agy with today's OpenCode free-limit evidence and zero Go credit, then checks that agy is chosen and no OpenCode config is written.
The peer fixture injects the same `entry_go_fallback` and child `agent` records a completed peer `enter` would write, then exercises the peer tick follow path against the same stand-in Overlord and workspace for post-take, pre-take positive and pre-take blocked free-limit observations.
It checks that the positive local and peer cases send exactly one model switch request with `providerID:"opencode-go"`, `id:"custom"` and the fixed continuation, and that a second pass or tick sends none.
The negative local and peer cases record zero model requests, a distinct `says` suffix with no exit-typing claim for pre-take, and the board reading with its claim stamp; `ac workspace look` lists the condition.
The refusal case records one request and no retry in the episode; the uncertain case repeats the identical request id and body across a busy 409 retry while staying `uncertain`, then clears the condition on success.
The lock test holds `.worker/.ac/free-limit.lock` across a pass and observes no switch until the lock is released.

## Actual OpenCode 2.6.3 synthetic-provider observation

Environment: `opencode --version` reported `2.6.3`, with a temporary `HOME` and project under `/tmp/opencode-observe`, and a local HTTP provider server on `127.0.0.1:18080`.
The provider returned HTTP 429 with `{"error":{"type":"FreeUsageLimitError","message":"Free limit reached"}}` for model `free`, and a streaming OpenAI-compatible assistant turn `GO_TURN_OK` for model `go`.
The configuration named provider `synthetic` with models `free` and `go` and base URL `http://127.0.0.1:18080/v1`.

The server-side run created a free-model session, sent one prompt, and observed `idle` failed with `provider.free-limit` status `429`.
It then sent the exact Overlord request shape: `POST /api/session/{id}/model` with `{"model":{"providerID":"synthetic","id":"go"}}` returned `204`; `POST /api/session/{id}/prompt` with the hashed `msg_...` id, `Continue from where you left off.`, `delivery:"queue"` and `resume:true` returned `200`.
The next assistant message had model `synthetic/go`, finish `stop`, text `GO_TURN_OK`, and a `model-switched` record named `synthetic/go`.
A repeat of the identical prompt returned the same user message id; the successful assistant turn count stayed `1` and the provider recorded no second Go call for the duplicate.
Captured output: `1. create free-model session ...`, `2. initial free turn failed: {"type": "provider.free-limit", "status": 429, ...}`, `3. model switch status: 204`, `5. Go turn: {"model": {"id": "go", "providerID": "synthetic", ...}, "finish": "stop", "text": "GO_TURN_OK"}`, `7. duplicate same id: {"returned_id": ..., "assistant_before": 1, "assistant_after": 1, "go_provider_calls_before": 1, "go_provider_calls_after": 1, "go_text_count": 1}`.

The TUI run used `opencode --auto --standalone --prompt work` in an isolated tmux socket with the same synthetic provider.
Its pane showed `Free limit reached` and `You've used today's free messages.` and its session was `failed` with model `free`.
The standalone TUI had a direct `serve --stdio --port 0` child; reading its loopback listener port and `OPENCODE_PASSWORD` from `/proc` gave the same private server Overlord discovers.
After `POST /api/session/{id}/model` returned `204` and the continuation prompt returned `200`, the session produced the `synthetic/go` `GO_TURN_OK` turn and a `model-switched` record while the tmux pane still displayed `Free limit reached`.
Repeating the identical prompt returned the same `msg_...` id and left one successful assistant turn and the same provider-call count.
Captured output: `2. dialog visible before recovery: True`, `3. model switch status: 204`, `5. Go turn: ... "text": "GO_TURN_OK"`, `6. dialog still visible after server turn: True`, `8. duplicate continuation: {"assistant_go_turns_before": 1, "assistant_go_turns_after": 1, "go_provider_calls_before": 2, "go_provider_calls_after": 2, "text_GO_TURN_OK_count": 1}`.

## Limits and remaining boundary

No public OpenCode 2.6.3 API exposes remaining free daily usage before a call, so ac does not predict exhaustion from an API or probe a model to discover it; it uses only a typed free-limit 429 already recorded in the same-home local database for the current UTC day as selection evidence, and handles the first such 429 at runtime.
The observed TUI dialog remains after the server-side session continues on Go; a person may still dismiss it.
Other CLIs, named starts, generic `rate_limit`/`go_limit` observations and stale or negative Go readings never use this switch.
The http scripts, tmux socket and temporary home above are observation fixtures outside the repository; the durable behavior is the checked code, generated rule, tests and documentation.
