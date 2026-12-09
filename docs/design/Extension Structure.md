---
profile: design
---

ac names two agent CLIs in its core, and the commander required on 2026-12-09 that it serve Claude Code, Codex, opencode, Muse Code and Antigravity (`agy`) alike, with a very good extension structure and its role properly separated from overlord's (conversation `036fee75-d4c8-4406-a018-c8bf51aee459`, events `544d7737-31b2-4381-8d64-4682f2370b0c` and `699b8961-b9e5-475b-8abc-f19e3667de15`).
This note fixes the boundary, one extension point, its enforcement and the order of work for the commander who adds a CLI and for every session; it implements nothing, its [review record](<reviews/Extension Structure.md>) holds what reshaped it, and it rests on seven principles.

1. Core names no agent, and structure plus a check hold it.
2. Built-in and external adapters use one contract; trust comes from installation, never from a manifest.
3. Records and authority stay in core; an extension holds no workspace credential and writes no record.
4. Extension output is an observation, never an instruction or a person's statement; core derives provenance from what it asked.
5. Fail closed: a failure, hang, flood, unknown field or unknown kind records nothing and never blocks a prompt.
6. Overlord owns what needs a live pane or can be forgotten when it closes, and ac owns what creates or depends on an attributable record or authority; when both apply, overlord observes or acts and ac decides and records over overlord's HTTP API, and neither copies the other.
7. No new mechanism: overlord's manifest shape, a stateless call, no daemon; a new extension point needs two implementations first.

## Existing practice

Where ac names an agent, read at `4cd4ff9`, under `crates/ac-cli/src` unless rooted; `web/src`, the Lean and TLA+ sources, `deploy` and `.githooks` name none, and [`Provider.lean`](../../crates/ac-cli/src/journal/spec/Provider.lean) holds only the spelling of an engine name.

| What ac needs from an agent | Where it is special-cased | Needed by ac |
|---|---|---|
| Read a transcript into the archive and tell a person's row from machine text | `conversations/codex.rs:32,179,187` (211 lines), `claude.rs:11,22,43` (154), `store.rs:16,20,36`, `mod.rs:1-2,20-26,90-126,159-194`, `lineage.rs:29-113`, `statements.rs:59`, `journal/intent.rs:79,126`, `journal/source_record.rs:66`, `journal/mod.rs:26`, `main.rs:16` | Yes; overlord keeps only a 240-character `latest_request`. |
| Hooks at prompt, start, resume and compaction that capture input and restore context | `conversations/context_hook.rs:18,23-41,64-70,217-281,388-391,461-464,508-529,592,634`; `.codex/context-hook.sh:3`, `.codex/build-context-hook.sh:25`, `.codex/hooks.json:9,22`, `.claude/settings.json:8,20`, `Makefile:45` | Yes; overlord's hooks report pane state, not context. |
| Which engines are agents, and session identity | `workspace/delivery/store.rs:63,90,238-240`, `delivery/client.rs:163-165`; `provider_session` is an opaque string (`journal/spec/Workspace.lean:180`, `workspace/operations.rs:132-147`) | The recorded id only; the allow-list and the match leave with step 3 of the [adoption](<Overlord Adoption.md>), which must land before any external adapter is usable. |
| A noninteractive run, skills, quota, typing | The run is not built ([duty run](<Duty Run.md>) step two); `.agents/skills/` with `.claude/skills/relieve` a link into it; no quota code; `workspace/delivery/pane.rs` | The run later and a skills location; quota and typing are overlord's. |
| Tests and contracts beside code | 270 mentions in tests, among them `web/tests/workspace-fixture.ts:31` and `web/tests/journal.spec.ts:25`; `Conversation Contract.md` (26 lines), `Delivery Contract.md:1,20,26,59`, `Workspace Contract.md:44,147,186`, `Journal Contract.md:18`, `web/Workspace.md:42,74,78`, `docs/Company Vocabulary.yaml:12,15,134`, `docs/Development.md:57,113-121,158-168` | Follow the code. |

The legacy runtime kept one policy file of models and an ordered carrier list per role, mapped five carriers onto three CLIs by model, skipped a carrier until its recorded quota reset and failed over to the next; taken from it are one place per CLI for invocation, reply and exhaustion signal, exhaustion only from what the provider reports, and a reset time that is never guessed; its pain was scatter: 51 of 599 files under `bin` name a CLI, three invocation builders drifted apart, the reply and the exhaustion signal each came from a different source per CLI, and opencode lived outside the policy in `seats/run.sh`.
Overlord's core knows panes and an abstract observation, and an agent is an adapter, built in (`claude`, `codex`, `agy`, `pi`) or an external `extension.json` with one `kind`, an `id` of at most 48 characters of `[a-z0-9-]` that is not a built-in's, a `command` given one JSON object on standard input, and a time limit; its parser keeps unknown keys (`crates/overlord-core/src/manifest.rs:45,77` and `src/ext/cli.rs:179` at `90948a0`).
Muse Code keeps a `session.jsonl` per session under `~/.local/share/muse/sessions` (2,514 seen by name here, contents unread, append-only unverified); `muse export` takes such a path and writes one replaced JSON document in which offsets mean nothing, and `muse sessions --json` gives no pid, pane or working directory.
An external overlord adapter, verified on a throwaway pane on 2026-12-09 and kept outside both repositories for now, binds the pane's Muse Code process to its session through the registry entry and session lock that the process holds open, and passed detection, a guarded send and three refusals over the external contract that upstream pull request corca-ai/overlord#20 extends with session id, exactness and input-clear; its weak points are that an empty input is told from a draft by a list of Muse Code's 17 tip texts, that turn state comes from the title spinner plus undocumented session-log events, and that approval prompts were never triggered.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| One extension point, the agent: `locate`, `decode` and `run` called by ac and one hook event pushed to ac; two adapters compiled in behind the same contract, others external in overlord's manifest shape | A new CLI is one package that also carries its overlord adapter; core cannot name one. Costs a small runner, one process start per call, and external rows that are never a person's. | Overlord's runner is 235 lines; ac's two readers already share `Snapshot`. |
| A Rust trait only, all five agents built in, or three more names added by hand | No runner and no manifest. Every CLI adds Rust to this repository, a package cannot serve overlord too, and by hand it repeats the legacy scatter. | Nine core files name an agent today for two CLIs; opencode and `agy` are not installed here. |
| Overlord's adapters also read transcripts and start runs for ac | One extension system. Puts the durable record and work that has no pane into a multiplexer whose core is demand-only and stateless. | Principle 6; overlord's design principles. |

## Smaller alternative

Considered: only the move of the two readers behind the contract, with no manifest and no runner; that is step 1 and is done first, and stopping there was dropped because Muse Code and opencode need an external overlord adapter anyway and one package should serve both sides.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| A row is a person's source only when its adapter is compiled into ac, the provider records a person and the row kind is known; a row from an external adapter never is | Lean | | |
| What a run's `exhausted` outcome does, beside failed and timed out in the duty rules | Lean | | |
| A call that exits non-zero, outlives its limit, exceeds the output cap, does not parse strictly, or names another session or adapter than core supplied is unavailable and its caller records nothing; one call per adapter at a time | Handwritten | Processes, locks and time limits are outside the model. | One contract test with a stand-in that fails, hangs, floods, lies about its session and answers. |
| Core names no agent | Handwritten | It is a property of crate visibility and source text. | The build, and the word check below. |

## Recommendation

Adopt the first option; the table places each responsibility and six cases by principle 6.

| Subject | Overlord | ac | Neither should |
|---|---|---|---|
| A live pane: which agent, state, questions, session id, typing, screen, files | Observes and acts | Records the engine and `provider_session` it expects, what is delivered to whom, conversations, work, goals, conditions | Keep a second copy of pane state; deliver through `codex queue` or `muse session-message` |
| Quota | Collects and shows | `exhausted` with the reported reset, as the outcome of a run that has no pane | Rotate carriers by quota before a measured need |
| Notifications | Pushes to a person; state transitions to notifiers | May become one notifier instead of polling, then reads `/api/sessions` since the event has no session id; not built until polling is measured to cost | Wake a session for a standing condition |
| Hooks | Its state hooks and status line | The context hook; one package ships both and neither reads the other's | Name an agent in either core |
| Starting or resuming an agent in a pane, with its permission mode, model and sandbox | Creates the terminal in the directory ac names, types the start line, which until its create takes a command is one line guarded only by the pane's recorded facts, reports the agent and its session id, types the exit and closes the pane; a person may still start one by hand | Decides and records the task, the agent and the slot before asking, supplies the adapter's argv, and registers the session overlord reports, as [worker sessions](<Worker Sessions.md>) ports from the legacy | Run tmux from ac |
| Case: a new worker pane; a resume after a crash | Creates or shows the pane and its new session id | Registers or relieves, and reads the old transcript through `locate` and `decode` | |
| Case: quota to choose an agent; pause all | `/api/quotas`; a person interrupts a turn there | Reads quota when it chooses and keeps none; holds every delivery | Build a second stop switch |
| Case: a transcript on the phone; an agent asks an agent | The live screen; types the delivery | The archived conversation on its page; the comment, its routing and its record | |

| Call | Core gives | Adapter answers | Limit |
|---|---|---|---|
| `locate` | session, the transcript path a hook event named, a lookup of the environment for the adapter's own variables | the path of the session's append-only file | 10 s |
| `turns` | the last records of that file | the shown messages of the selected branch, oldest first, each user, unknown or assistant, classified as `decode` classifies | 30 s and 16 MiB a batch |
| `checkout`, `session_kind` | a session captured earlier, and its last records on request | the checkout it ran in; interactive, headless or unknown | 10 s |
| `decode` | one source record, or a stored event | session when the record names it; the event with the provider's content and record preserved; marks; position facts (ordinal, rollback); for a file, its lineage fact (history mode, history base, rollout id) | 30 s and 16 MiB a batch |
| `run` | prompt file, working directory, `read-only` or `write`, model, effort, seconds | `completed`, `failed` or `exhausted`, reply, session, optional reset time | the given seconds plus 30 |
| hook event, pushed | `ac conversations context-hook AGENT` reads the event (prompt, start, resume, clear, compact or another start), session, turn, optional prompt and transcript, and takes the checkout from its own working directory | optional message and context, which the package's shim renders for its CLI | 15 s |

The table is the contract as step 2 built it; `checkout` and `session_kind` are in-process callbacks that an external adapter cannot take, so the first commit of step 3 folds them into optional answers of `locate` and `turns`, where a missing answer means unknown and records nothing, and once ac starts sessions itself it already knows both.
`decode` is a pure decoder, and an external adapter receives a batch of records as JSON Lines in one process and returns one line per record: core keeps the bytes, digest, offsets, snapshot and changed-while-reading check and supplies session and adapter id from registration, and the ranges `codex.rs:17-21,52-65,98-108,167-175`, `claude.rs:11-19,145-153`, `lineage.rs:32,74-78,112-126`, `statements.rs:59` and `Conversation Contract.md:19` were read to confirm that every stored field is produced as today and that marks stay derivable from the stored row.
A CLI in which the commander speaks therefore needs a compiled-in adapter, reviewed and pinned with the binary, or the commander's words must arrive through the page as [attested speech](<Workspace Authority.md>); an external adapter's rows can be read but never cited as the commander's and never source an intent.
Core starts `run` inside the duty run's confined unit, where the flag only configures the CLI's tools, kills the process group at the limit and caps scratch; `locate` and `decode` by an external adapter are not confined, so such a package runs with the user's file access and principle 3 holds for it only by installation trust until those calls are confined too.
Adapters compiled in live in a separate crate that exposes only the trait and a registry, so core cannot name one; a word check in `make verify` is the second guard, lands when it passes clean, and permanently allows only persisted names: `codex-inputs.sqlite3`, the `DEFAULT 'codex'` column and the frozen fixture.
A shared package is claimed for external agents only: ac reads the folder overlord installed, takes `id` and an `ac` object from the same `extension.json`, and enables it by a line in its own list file under `~/.config/agent-company`, which the hook can read although the CLI starts it; one test on our overlord branch promises that unknown manifest keys survive, and strict parsing replaces a Lean manifest rule.
The hook's built-in path is verified by the hash-pinned binary as today, an external shim is accepted only for a listed id, and what it captures falls under the person rule above.

Left alone:

- Reporters and event sources are already an extension point, a command plus its exit status, bound to principles 3 to 5 without a manifest.
- Identity and attestation are core, because they are authority.
- Document profiles are a closed set in Lean.
- Page panels and notifying the commander are overlord's.
- The multiplexer is not an extension point until a second one exists.

Marks: V help output or file names read here, L ran in the legacy runtime, D public documentation, R recalled, `?` unknown; every opencode and `agy` cell is unverified.

| Need | Claude Code | Codex | Muse Code | opencode | `agy` |
|---|---|---|---|---|---|
| Transcript; person row | `~/.claude/projects/*/SESSION.jsonl` L; origin field, built | `~/.codex/sessions/Y/M/D/rollout-*.jsonl` L; provenance, built | `session.jsonl` V, format ?; ? | SQLite, `opencode export ID` D; ? | ?; ? |
| Run; read-only; reply; exhaustion | `claude -p` L; tool and permission flags V L; `result` L; stderr text L | `codex exec -` L; `-s read-only` V L; `-o FILE` V L; `rate_limits` in the rollout L | `muse exec --prompt-file` V L; `--disable-write --disable-shell` V L; `--json` terminal event L; `muse usage --json` V L | `opencode run` D; config rules D; `--format json` D; ? | `agy -p` D; `--sandbox` D; `response` D; ? |
| Hooks; skills; overlord side | `settings.json`; `.claude/skills`; built in | `.codex/hooks.json`; `.agents/skills` R; built in | plugin hooks V, events ?; `muse skills import` V; external, verified on a throwaway pane | JS plugins D; `.agents/skills` D; external by file-state drop D | `hooks.json` D; `.agents/skills` D; built in |

| Step | What | Expected lines | Status |
|---|---|---|---|
| 1 | The adapter crate with trait and registry; `claude.rs` and `codex.rs` move behind `decode`; the person rule; `import AGENT` and `select` replace the three old commands | rust +90 and 365 moved, lean +15, rust-test +30, docs +30 −10 | Built on `ext/step-1` without `locate` and without Lean, as the [contract](<../../crates/ac-cli/src/conversations/Conversation Contract.md#agent-adapters>) states; the old command names stay as aliases until the commander answers question 3 |
| 2 | The context hook reads the pushed event; `codex_tail`, `claude_tail`, the `Provider` enum and the thread-state lookups give way to `locate` and `decode`; neutral engine names in tests; the word check lands | rust −150 +50, rust-test −60 +40, docs moved | Built on `ext/step-2`, as the [contract](<../../crates/ac-cli/src/conversations/Conversation Contract.md#agent-adapters>) states: `hook`, `locate`, `checkout`, `session_kind` and `turns` replace the enum, the tail readers and the thread-state lookups, and the adapter reads its own home from its own environment variables; the built-in event carries no session kind or checkout, which the hook asks only about earlier sessions; the hook shows a row exactly when an import would archive it; `snapshots` has a nullable `agent` column that selects the adapter asked and grants nothing by itself, where NULL means the legacy choice by row shape and the schema version stays; the word check passes with its three entries; test files keep agent names as data |
| 3 | After the adoption's step 3: the external runner with its limits and lock, the list file, and the first external package with its overlord adapter, qualified by hand | rust +130, rust-test +70, docs +40 | Not started |
| 4 | `run` and `exhausted`, with the duty run's step two; opencode and `agy` packages follow outside core once installed on a host | rust +80, lean +10 | Not started |

Each step leaves `make verify` passing; totals in core are rust about +200, rust-test +80, lean +25, tla 0, web 0 and docs +60, so this buys a capability, not a deletion.
The assumption most likely to change this is that Muse Code's session file can be decoded record by record; if it cannot, its adapter must be compiled in or export whole documents, and `locate` changes for it.

Questions only the commander can answer:

1. Which hosts get opencode and `agy`, so their rows can be verified?
2. Does Muse Code get a compiled-in adapter now, which it needs if you will talk to a Muse Code session?
3. May `import-codex`, `import-claude` and `select-codex` be removed with no alias?
4. Which agent runs the duty run first?

## Acceptance

- After step 1 the receipts for the fixture transcripts keep their digests, event identities and stored rows, and core does not compile when it names an adapter module.
- The contract test gives the same cases to a compiled-in adapter and a stand-in external one; a stand-in that hangs, floods or names another session records nothing, and a row it decodes is refused as an intent's source.
- The first external package touches nothing in core, passes `overlord ext check` from the same folder, and the word check passes with only its three permanent entries.
