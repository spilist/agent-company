---
profile: design
---

The commander asked to leave a post-it for an Overlord temporary terminal, perform a command such as `aws login`, and return easily; the original is event `3c5c0b99` in the workspace conversation. The task initially asked for the machine of its receiving session. Main's recorded decision `comment-postit-term-scope` narrows this implementation to the ac controller's machine, using the locally configured task repository checkout. A remote receiving machine remains unsupported and is identified in the page. The commander still decides whether the phone experience works.

## Existing practice

The legacy runtime's terminal work is described in [Overlord Adoption](<Overlord Adoption.md>): Overlord owns the terminal page and tmux creation. Its `terminal-create` accepts a request id, kind, optional target and cwd; it holds at most 128 creation receipts in memory. A 409 can follow a tmux window creation, so it does not prove that nothing opened. ac already links to Overlord's `/t/HOST/PANE?from=...` and Overlord links back to the board. The existing worker helper retries uncertain creation, which is unsuitable here because its receipts disappear on restart.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| Reserve once in ac, call local Overlord once | A durable audit and no automatic duplicate for a key; an interrupted request remains uncertain even if no call was made. | SQLite commits the reservation before the HTTP request; [model](../../crates/ac-cli/src/journal/spec/TerminalOpen.tla). |
| Retry Overlord with the same id | Simple on transient loss, but can duplicate after receipt eviction or daemon restart. | `vendor/overlord/src/viewport/layout.rs` retains 128 receipts in process memory. |
| Only link the existing receiver terminal | No mutation or persistent record, but does not create a shell for the commander. | `terminalLink` points at the receiver's existing pane. |

## Smaller alternative

A client-authored comment followed by an Overlord call cannot distinguish the transaction that first inserted a request from a replay, and would turn an audit event into an agent delivery. The separate bounded audit record commits with the reservation and is projected into the conversation without changing its input coverage.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| Commander, registered mapped repository, local daemon and unambiguous task required for a new opening | Lean | | The HTTP boundary supplies the actual authenticated actor, thread, path and daemon facts. |
| A request key binds one thread, its first reservation alone calls Overlord, crash stays uncertain, success is recorded | TLA+ | | SQLite and HTTP tests cover replay, concurrent reservation and malformed or refused responses. |
| Resolve a thread to its direct task or one linked work interpretation and the task's repository, then look up its local checkout | Handwritten | The graph and filesystem are external inputs; the existing generated repository selection chooses the task, mission or home repository. | Process test with linked work and local mapping; ambiguous and missing mapping refuse. |
| Validate the returned tmux pane and local loopback HTTP endpoint; encode the Overlord page address | Handwritten | These are OS and network boundary observations, not facts known to the model. | HTTP and browser tests for response and navigation. |
| Stop accepting new openings once 10,000 audit events are retained | Handwritten | A storage capacity bound rather than a workflow transition; no old event is discarded. | Check the refusal at the SQLite boundary. |

The Lean definition is `terminal_access` in [Repository.lean](../../crates/ac-cli/src/journal/spec/Repository.lean), and the ordering model is [TerminalOpen.tla](../../crates/ac-cli/src/journal/spec/TerminalOpen.tla). This change adds code because the existing link cannot create or audit a separate shell.

## Recommendation

The commander sends one opening request from a post-it with one task. ac commits an uncertain event with the authenticated actor and time, then makes one call, and marks it opened only after a valid pane response. Concurrent calls and replays of the same key do not create another window. A browser response loss, server crash, error or malformed response is uncertain; the page points to Overlord and does not retry automatically. A new tap uses a new key. The window is closed by the commander. Repository association that cannot be resolved uniquely refuses rather than guessing. Event history is capped at 10,000; when full opening is refused until an operator decides how to retain and archive the history.

## Acceptance

A phone-sized browser shows the copyable requested command beside the opening button, opens the returned local shell in the same tab, returns to the conversation through Overlord's board link and back, and shows the actor, time and uncertain result when the outcome is unknown. The commander tests a real login on a phone. The model and tests cannot establish that human judgment or remote machine support.
