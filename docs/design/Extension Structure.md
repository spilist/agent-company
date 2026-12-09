---
profile: design
---

ac names two agent CLIs in its core and must serve five: Claude Code, Codex, opencode, Muse Code and Antigravity (`agy`).
The commander required on 2026-12-09 that ac be usable with all five alike, that its extension structure be very good as overlord's is good, and that the roles of ac and overlord be properly separated; the operations officer relayed it, and its archived event is not yet cited here.
This note fixes the boundary, one extension point, the check that keeps agent names out of core, and the order of work, for the commander who adds a CLI and for every session whatever CLI it runs in; it implements nothing.

## Existing practice

Where ac names an agent, read at `4cd4ff9`, under `crates/ac-cli/src` unless rooted; `web/src`, the Lean and TLA+ sources, `deploy` and `.githooks` name none, and [`Provider.lean`](../../crates/ac-cli/src/journal/spec/Provider.lean) holds only the spelling of an engine name.

| What ac needs from an agent | Where it is special-cased | Needed by ac |
|---|---|---|
| Read a transcript into the archive and tell a person's row from machine text | `conversations/codex.rs:32,179,187` (211 lines), `claude.rs:11,22,43` (154), `store.rs:16,20,36`, `mod.rs:1-2,20-26,90-126,159-194`, `lineage.rs:29-113`, `statements.rs:59`, `journal/intent.rs:79,126`, `journal/source_record.rs:66`, `journal/mod.rs:26` | Yes; overlord keeps only a 240-character `latest_request`. |
| Hooks at prompt, start, resume and compaction that capture input and restore context | `conversations/context_hook.rs:18,23-41,64-70,217-246,388-391,508-529,592,634`; `.codex/context-hook.sh:3`, `.codex/hooks.json:9,22`, `.claude/settings.json:8,20`, `Makefile:45` | Yes; overlord's hooks report pane state, not context. |
| Which engines are agents, and session identity | `workspace/delivery/store.rs:63,90,238-240`, `delivery/client.rs:163-165`; `provider_session` is an opaque string (`journal/spec/Workspace.lean:180`, `workspace/operations.rs:132-147`) | Only "is an agent" and the recorded id; observing and matching become overlord's under the [adoption](<Overlord Adoption.md>). |
| One noninteractive run with tool limits and a reply | Not built; designed in the [duty run](<Duty Run.md>) step two | Yes, when that step is enabled. |
| Where skills live | `.agents/skills/`, with `.claude/skills/relieve` a link into it; `.agents/skills/relieve/SKILL.md:3` | A location only. |
| Quota, screen reading and typing | No quota code; `workspace/delivery/pane.rs`, `deploy/agent-company-pane@.service` | No; overlord's, and the pane code leaves with the adoption. |
| Tests and contracts beside code | 270 mentions in Rust and page tests; `Conversation Contract.md` (26 lines), `Delivery Contract.md:1,20,26,59`, `Workspace Contract.md:44,147,186`, `Journal Contract.md:18`, `web/Workspace.md:42,74,78`, `docs/Company Vocabulary.yaml:12,15,134`, `docs/Development.md:57,113-121,158-168` | Follow the code. |

The legacy runtime's carrier abstraction was one policy file of models and an ordered carrier list per role (fix, sweep, decide, verify, feedback), a rotation that skipped a carrier until its recorded quota reset, and failover to the next.
Taken from it: one place per CLI for its invocation, reply and exhaustion signal, exhaustion only from what the provider reports and never from reply text, and a reset time that is never guessed; rotation by quota is not taken, since nothing in ac needs it yet.
Its pain was scatter: 51 of 599 files under `bin` name a CLI, three invocation builders drifted apart (`tool_policy.py`, `readonly_command.py`, `retro/carrier.py`), the reply came from a file, a JSON field or a stream event by CLI, exhaustion from a rollout file, a `muse usage` probe or stderr text, and opencode lived only in `seats/run.sh` outside the policy.
Overlord's core knows panes and an abstract observation; an agent is an adapter, built in (`claude`, `codex`, `agy`, `pi`) or external: an `extension.json` with `api_version`, `id`, `kind`, `command`, `timeout_ms` and `requires`, off until enabled, given one JSON object on standard input and read as one on standard output; its manifest parser does not refuse unknown keys (`crates/overlord-core/src/manifest.rs:45` at `90948a0`), and its notifier event carries host, pane, agent and states but no session id (`traits.rs:31`).

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| One extension point, the agent, with operations `locate`, `read` and `run` called by ac and one hook event pushed to ac; two built in behind the same contract, others external in overlord's manifest shape | A new CLI is one package that also carries its overlord adapter; core names none and a check holds that. Costs a small runner and one process start per call. | Overlord's runner is 235 lines; ac's two readers already share `Snapshot`. |
| A Rust trait only, all five agents built in, or three more names added by hand | No runner and no manifest. Every CLI adds Rust to this repository, a package cannot serve overlord too, and by hand it repeats the legacy scatter. | Nine core files name an agent today for two CLIs; opencode and `agy` are not installed here. |
| Overlord's adapters also read transcripts and start runs for ac | One extension system. Puts the durable record and work that has no pane into a multiplexer whose core is demand-only and stateless. | Overlord's design principles. |

## Smaller alternative

Considered: only the check and the move of the two readers behind a Rust trait, with no manifest and no runner; that is step 1 below and is done first; stopping there was dropped because Muse Code and opencode need an external overlord adapter anyway, and one package for both sides needs the external contract.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| A manifest is admitted when its `id` passes the existing engine-name rule, its version is 1, every operation is one of the four and every time limit is within bounds | Lean | | |
| Who an archived row is attributed to: the adapter reports the provider's record and marks as facts, and `SourceOrigin.lean` decides, unchanged | Lean | | |
| What a run's `exhausted` outcome does, beside failed and timed out in the duty rules | Lean | | |
| A session is an agent's when its engine names an admitted adapter | Handwritten | It is a lookup among installed manifests that supplies a fact the delivery rule already takes. | A process test with a stand-in adapter. |
| A call that exits non-zero, outlives its limit, exceeds the output cap or does not parse strictly is unavailable, and its caller records nothing | Handwritten | Processes and time limits are outside the model. | One contract test with a stand-in that fails, hangs, floods and answers. |
| Core names no agent | Handwritten | It is a property of source text, not of behaviour. | The check below. |

No rule is placed in TLA+: a call holds no state between invocations, and one run at a time is already the duty run's row.

## Recommendation

Adopt the first option, with this boundary rule: overlord owns what is true of a live terminal on a host now and may be forgotten when the pane closes; ac owns what must stay true and attributable after it, and per agent asks only for what watching and typing into a pane cannot give; the evidence confirms the starting position, with a refinement in each of the last three rows.

| Overlord does | ac does | Neither should |
|---|---|---|
| Which pane runs which agent, its state, questions and live session id | Who is who and with what authority; the registered engine and `provider_session` it expects to see | Keep a second copy of pane state |
| Typing safely, the live screen, files and previewers | What is delivered to whom and the record of it; conversations, work, goals, standing conditions | Deliver through a CLI's own session messaging (`codex queue`, `muse session-message`), or serve machine files twice |
| Quota collection and display | `exhausted` with the reported reset, as an outcome of a run that has no pane | Rotate carriers by quota before a measured need |
| Push to a person; state transitions to notifiers | ac may become one notifier, woken instead of polling, and then reads `/api/sessions` itself because the event has no session id; not built until polling is measured to cost | Wake a session for a standing condition |
| Its own state hooks and status line | The context hook, transcript reading and the duty run; both hook sets ship in one package and neither reads the other's | Name an agent in either core |

### The extension point

There is one, the agent, identified by the engine name, which is also overlord's agent id.
Every call is the manifest's command run in the package folder with one JSON object on standard input and one on standard output, as in overlord.

| Operation | Input | Output | Limit |
|---|---|---|---|
| `locate` | session, working directory, scratch folder | path of a stable transcript file, written into scratch when the CLI only exports | 10 s |
| `read` | path, byte offset | session, covered offset, and per row: id, time, role, kind, text, the provider's person record, marks, optional history base | 30 s, 16 MiB |
| `run` | prompt file, working directory, `read-only` or `write`, optional tool list and schema, seconds | `completed`, `failed` or `exhausted`, reply, session, optional reset time and cost | the given seconds plus 30 |
| hook event, pushed | `ac conversations context-hook` reads agent, event (prompt, start, resume, clear, compact), session, working directory, optional prompt and transcript | optional message and context, which the package's shim renders for its CLI | 15 s; a failure never blocks a prompt |

`claude` and `codex` are built in under `crates/ac-cli/src/agents/` behind one Rust trait, and `ac agent call ID` exposes any adapter through the same JSON, so one contract test covers both kinds.
An external package is a folder with `extension.json`, enabled only by being listed in `AC_EXTENSIONS`; there is no add, enable or remove command.
A shared manifest is feasible: ac reads `id`, `requires` and an `ac` object holding `api_version`, `command` and `operations`, which overlord ignores today, and one test on our overlord branch makes that a promise.
Skills are not an extension point, since `.agents/skills` is the one location and a package states the link its CLI needs; the files a CLI dictates, such as `.claude/settings.json` and `.codex/hooks.json`, stay static and call the shim.
Left alone, because each is already agent-free and has a simpler shape of its own: readings from any reporter (`workspace/watch.rs`, a command and its exit status), the duty occurrences they create, and the document profiles, a closed set owned by Lean.

The check is one Rust test in `make verify`: it reads every `id` and `aliases` entry of the built-in table and of `extensions/*/extension.json` and fails when one appears as a word in `crates/ac-cli/src` outside `agents/`, `web/src`, `web/tests`, `deploy`, `Makefile`, `.githooks` or `docs/Company Vocabulary.yaml`; a baseline file lists today's offending files and may only shrink, as `design-baseline.txt` does.

Capabilities, marked V for help output read here, L for ran in the legacy runtime, D for public documentation and unverified, R for recalled and unverified, and `?` for unknown; every opencode and `agy` cell is unverified.

| Need | Claude Code | Codex | Muse Code | opencode | `agy` |
|---|---|---|---|---|---|
| Transcript; person or machine row | `~/.claude/projects/*/SESSION.jsonl` L; origin field, built | `~/.codex/sessions/Y/M/D/rollout-*.jsonl` L; provenance, built | `muse export --session ID --out FILE` V; ? | SQLite, `opencode export ID` D; ? | ?; ? |
| Headless run; read-only | `claude -p`, prompt on stdin L; `--allowedTools`, `--disallowedTools`, `--permission-mode` V L | `codex exec -` L; `-s read-only` V L | `muse exec --prompt-file` V L; `--disable-write --disable-shell --disable-web-tools` V L | `opencode run` D; permission rules in config D | `agy -p` D; `--sandbox` D |
| Reply; exhaustion | `result` of `--output-format json` L; stderr and error result text L | `-o FILE` V L; `rate_limits` in the rollout L | terminal event of `--json` L; `muse usage --json` V L | `--format json` D, field ?; ? | `response` D; ? |
| Hooks; skills | `settings.json`, built; `.claude/skills` | `.codex/hooks.json`, built; `.agents/skills` R | plugin hooks V, events ?; `muse skills import` V, project path ? | JS plugins D; `.agents/skills` or `.claude/skills` D | `hooks.json` under `.agents` D; `.agents/skills` D |
| Session messaging | none V | `codex queue` V | `muse session-message` V | ? | none D |
| Overlord side | built in | built in | external: process match and `muse sessions --json` V | external: file-state drop from a plugin D | built in |

| Step | What | Expected lines |
|---|---|---|
| 1 | The check with its baseline; move `claude.rs` and `codex.rs` under `agents/` behind the trait; `import AGENT` and `select` replace `import-codex`, `import-claude` and `select-codex`; neutral engine names in tests | rust +60 and 365 moved, rust-test +40, docs +30 −10 |
| 2 | The context hook reads the pushed event; `codex_tail`, `claude_tail`, the `Provider` enum and the thread-state lookup give way to `locate` and `read`; shims move beside their adapters; the baseline empties | rust −150 +40, rust-test −60, docs moved |
| 3 | `ac agent call`, `AC_EXTENSIONS`, the manifest rule and the runner; the Muse Code package with its overlord adapter, qualified by hand | rust +120, lean +25, rust-test +60, docs +40 |
| 4 | `run`, when the duty run's step two is enabled, for one built-in agent | rust +90, lean +10 |
| 5 | opencode and `agy` packages, after they are installed on a host | outside core |

Each step leaves `make verify` passing; totals in core are rust about +160, rust-test +40, lean +35, tla 0, web 0 and docs +60, so this design buys a capability, not a deletion, and each later CLI then costs nothing in core; the delivery lines that name engines leave with the adoption's step 3 and are not counted.

Questions only the commander can answer:

1. Is Muse Code the third agent, and will opencode and `agy` be installed on a host so their rows can be verified?
2. May the old command names be removed outright, with no alias?
3. Do shared packages live in this repository under `extensions/`, in overlord's, or in a third?
4. May a CLI whose transcript cannot show a person's origin be used as a session whose rows are never cited as the commander's?

The assumption most likely to change this is that one process start per call is cheap enough for the prompt hook; if it is not, the hook stays in-process for built-in agents, which the trait already allows; this design follows the [overlord adoption](<Overlord Adoption.md>) and the [duty run](<Duty Run.md>) and changes neither.

## Acceptance

- `make verify` fails when a line naming an agent is added to core, shown by a broken variant, and the baseline file is empty after step 2.
- The existing import and hook tests pass with only command and engine names changed, and receipts for the fixture transcripts keep their digests and event identities.
- The contract test gives the same cases to a built-in adapter through `ac agent call` and to a stand-in external one; a stand-in that hangs is stopped at its limit and nothing is recorded.
- `git diff --stat` of the Muse Code step touches nothing under `crates/ac-cli/src` outside the runner, and the same folder passes `overlord ext check`.
